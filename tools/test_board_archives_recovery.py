"""Archive transaction contract, diagnostics and recovery. Temporary boards only.

Real 7z is used when available (Windows, for the share-lock proofs); the
portable cases use sys.executable as a stand-in and only exercise refusals.
Run from tools/: python -B -m unittest test_board_archives_recovery
"""
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock
import board_archives as archives
from board_archives import ArchiveBusy,BoardArchives,LOCK_SCHEMA,CATALOG,lock_clearance,lock_facts,pid_state,sha,seven_zip

TOOLS=Path(__file__).resolve().parent
try:ZIP=seven_zip()
except ValueError:ZIP=None
WINDOWS_ZIP=unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows file-sharing locks required')
WINDOWS=unittest.skipUnless(sys.platform=='win32','Windows file-sharing locks required')


class Crash(BaseException):
    """Stands in for a killed process: passes through every `except Exception`."""


HOLD='''
import os,sys
sys.path.insert(0,{tools!r})
from board_archives import BoardArchives
manager=BoardArchives({root!r},{exe!r})
guard=manager.transaction();guard.__enter__()
print('locked',flush=True)
if sys.argv[1]=='crash':os._exit(0)
sys.stdin.readline()
guard.__exit__(None,None,None)
'''
CLIENT='''
import sys,time
sys.path.insert(0,{tools!r})
from board_archives import BoardArchives
manager=BoardArchives({root!r},{exe!r})
with manager.transaction(timeout=60):
    with open({log!r},'a') as stream:stream.write('start '+sys.argv[1]+'\\n')
    time.sleep(0.4)
    with open({log!r},'a') as stream:stream.write('end '+sys.argv[1]+'\\n')
'''


def dead_pid():
    child=subprocess.Popen([sys.executable,'-c','pass']);child.wait();return child.pid


def snapshot(root):
    result={}
    for path in sorted(Path(root).rglob('*')):
        info=path.stat() # directory mtimes change when a lock is created and removed, so only files are compared
        result[str(path.relative_to(root))]=(info.st_size,info.st_mtime_ns,sha(path)) if path.is_file() else 'directory'
    return result


class BoardCase(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name).resolve();self.folder=self.root/'agent-board/completed';self.folder.mkdir(parents=True)
        self.lock=self.folder/'.archive.lock'
        self.first=[self.loose('ACH-001-task.md',b'first task\r\n','2026-10'),self.loose('ACH-002-fix.patch',b'--- a\n+++ b\n','2026-11')]
        self.plan=self.write_plan(self.first)

    def manager(self,exe=None):return BoardArchives(self.root,exe or ZIP or sys.executable)

    def loose(self,name,data,month):
        path=self.folder/name;path.write_bytes(data)
        return dict(path='agent-board/completed/'+name,name=name,month=month,size=len(data),sha256=sha(path),task_id=name[:7],date_basis='test')

    def write_plan(self,entries,name='plan.json'):
        path=self.root/name
        path.write_text(json.dumps(dict(schema='ach-agent-board-monthly-archive-plan-v1',entries=entries)));return path

    def second_plan(self):
        rows=[self.loose('ACH-003-new.md',b'third task','2026-10'),self.loose('ACH-004-new.md',b'fourth task','2026-11')]
        return rows,self.write_plan(rows,'plan2.json')

    def codes(self,report):return sorted(f['code'] for f in report['findings'])

    def finding(self,report,code,subject=None):
        found=[f for f in report['findings'] if f['code']==code and (subject is None or f['subject']==subject)]
        self.assertEqual(len(found),1,(code,subject,self.codes(report)));return found[0]

    def loose_files(self):
        return {p.name:p.read_bytes() for p in self.folder.iterdir()
                if p.is_file() and not p.name.startswith(('.','2026-')) and p.suffix!='.7z' and p.name!=CATALOG}

    def write_lock(self,**more):
        meta=dict(schema=LOCK_SCHEMA,token='fabricated',pid=os.getpid(),host=platform.node(),created='2026-11-12T00:00:00+00:00');meta.update(more)
        self.lock.write_text(json.dumps(meta));return meta


class TransactionContractTests(BoardCase):
    def test_transaction_is_reentrant_and_public_operations_take_it_themselves(self):
        manager=self.manager(sys.executable)
        self.assertFalse(manager.held)
        with manager.transaction():
            self.assertTrue(manager.held);self.assertTrue(self.lock.exists())
            with manager.transaction():
                manager.write_inventories(dict(archives={}))  # a public mutator inside a held transaction must not deadlock
                self.assertTrue(manager.held)
            self.assertTrue(self.lock.exists(),'inner exit must not release the outer transaction')
        self.assertFalse(manager.held);self.assertFalse(self.lock.exists())
        manager.write_inventories(dict(archives={}))  # and it acquires and releases by itself
        self.assertFalse(self.lock.exists())

    def test_lock_is_released_when_the_body_fails(self):
        manager=self.manager(sys.executable)
        with self.assertRaises(RuntimeError):
            with manager.transaction():raise RuntimeError('boom')
        self.assertFalse(self.lock.exists());self.assertFalse(manager.held)
        with manager.transaction():pass

    def test_unlocked_private_operations_are_refused(self):
        manager=self.manager(sys.executable)
        for call in (lambda:manager._pack(self.plan),lambda:manager._compact(dict()),lambda:manager._restore('x',None)):
            with self.assertRaisesRegex(ValueError,'transaction\\(\\) must be held'):call()
        self.assertFalse(self.lock.exists())

    def test_second_manager_in_the_same_thread_fails_at_once_even_with_a_timeout(self):
        first=self.manager(sys.executable);second=self.manager(sys.executable)
        with first.transaction():
            started=time.monotonic()
            with self.assertRaises(FileExistsError) as caught:
                with second.transaction(timeout=30):self.fail('nested second lock acquired')
            self.assertIsInstance(caught.exception,ArchiveBusy)
            self.assertLess(time.monotonic()-started,5,'waiting on a lock this thread holds would deadlock')
            self.assertIn('reuse that manager',str(caught.exception))
        self.assertFalse(self.lock.exists())

    def test_other_threads_fail_clearly_or_serialize_behind_the_holder(self):
        holder=self.manager(sys.executable);other=self.manager(sys.executable);ready=threading.Event();release=threading.Event();order=[]
        def hold():
            with holder.transaction():
                ready.set();release.wait(20)
        thread=threading.Thread(target=hold);thread.start();self.assertTrue(ready.wait(10))
        try:
            with self.assertRaises(ArchiveBusy) as other_process:
                with other.transaction():pass
            self.assertIn('pid %d'%os.getpid(),str(other_process.exception))
            with self.assertRaisesRegex(ArchiveBusy,'another thread using this manager'):
                with holder.transaction():pass
            def wait_then_run():
                with other.transaction(timeout=20):order.append('waiter')
            waiter=threading.Thread(target=wait_then_run);waiter.start();time.sleep(0.3)
            self.assertEqual(order,[],'the waiter must not enter while the holder is active')
            order.append('release');release.set();thread.join(10);waiter.join(10)
        finally:
            release.set();thread.join(10)
        self.assertEqual(order,['release','waiter']);self.assertFalse(self.lock.exists())

    def test_concurrent_library_clients_in_separate_processes_serialize(self):
        log=self.root/'clients.log'
        code=CLIENT.format(tools=str(TOOLS),root=str(self.root),exe=sys.executable,log=str(log))
        clients=[subprocess.Popen([sys.executable,'-c',code,str(i)],stderr=subprocess.PIPE,text=True) for i in range(4)]
        errors=[c.communicate(timeout=120)[1] for c in clients]
        self.assertEqual([c.returncode for c in clients],[0]*4,errors)
        events=[line.split() for line in log.read_text().splitlines()]
        self.assertEqual([e[0] for e in events],['start','end']*4,'critical sections interleaved: '+repr(events))
        for index in range(0,8,2):self.assertEqual(events[index][1],events[index+1][1])
        self.assertEqual(sorted(e[1] for e in events[0::2]),['0','1','2','3'])
        self.assertFalse(self.lock.exists())

    def test_fake_cli_client_gets_a_clear_busy_exit_while_a_library_holds_the_lock(self):
        manager=self.manager(sys.executable)
        command=[sys.executable,'-B',str(TOOLS/'board_archives.py'),'--root',str(self.root),'--seven-zip',sys.executable]
        with manager.transaction():
            result=subprocess.run([*command,'verify'],capture_output=True,text=True,timeout=60)
            self.assertEqual(result.returncode,3,result.stderr)
            self.assertIn('archive busy',result.stderr);self.assertIn('pid %d'%os.getpid(),result.stderr)
            self.assertEqual(result.stdout,'')
            inspect=subprocess.run([*command,'inspect','--no-integrity'],capture_output=True,text=True,timeout=60)
            report=json.loads(inspect.stdout)  # inspection is read-only: no lock needed, and it reports the owner
            self.assertIn('lock-held',[f['code'] for f in report['findings']]);self.assertEqual(inspect.returncode,0)

    def test_cli_input_errors_are_clean_exits_not_tracebacks(self):
        stand_in=sys.executable
        result=subprocess.run([sys.executable,'-B',str(TOOLS/'board_archives.py'),'--root',str(self.root),'--seven-zip',stand_in,'restore'],
                              capture_output=True,text=True,timeout=60)
        self.assertEqual(result.returncode,2);self.assertIn('choose exactly one',result.stderr);self.assertNotIn('Traceback',result.stderr)


class LockDiagnosticTests(BoardCase):
    def test_lock_clearance_never_trusts_a_pid_alone(self):
        alive=lock_facts(json.dumps(dict(schema=LOCK_SCHEMA,token='t',pid=os.getpid(),host=platform.node())).encode())
        self.assertEqual(alive['pid_state'],'alive')
        self.assertEqual(lock_clearance(alive,None)[0],False);self.assertTrue(lock_clearance(alive,None)[2])
        self.assertTrue(lock_clearance(alive,alive['sha256'])[0])
        self.assertFalse(lock_clearance(alive,'0'*64)[0])
        legacy=lock_facts(str(dead_pid()).encode())
        self.assertEqual(legacy['pid_state'],'not-running')
        self.assertFalse(lock_clearance(legacy,None)[0],'a dead legacy pid alone is not proof')
        self.assertTrue(lock_clearance(legacy,legacy['sha256'])[0])
        running_legacy=lock_facts(str(os.getpid()).encode())
        self.assertFalse(lock_clearance(running_legacy,running_legacy['sha256'])[0],'confirmation cannot clear a running legacy pid')
        foreign=lock_facts(json.dumps(dict(schema=LOCK_SCHEMA,token='t',pid=dead_pid(),host='some-other-host')).encode())
        self.assertFalse(lock_clearance(foreign,foreign['sha256'])[0])
        junk=lock_facts(b'\x00garbage')
        self.assertFalse(lock_clearance(junk,None)[0]);self.assertTrue(lock_clearance(junk,junk['sha256'])[0])

    def test_pid_state_reports_live_and_exited_processes_without_signalling_them(self):
        self.assertEqual(pid_state(os.getpid()),'alive');self.assertEqual(pid_state(dead_pid()),'not-running')
        self.assertEqual(pid_state(0),'unknown');self.assertEqual(pid_state(True),'unknown');self.assertEqual(pid_state('x'),'unknown')

    def test_without_windows_share_locks_ownership_is_unprovable_and_the_lock_is_kept(self):
        self.write_lock(pid=dead_pid());manager=self.manager(sys.executable)
        with mock.patch.object(archives.sys,'platform','linux'):
            report=manager.inspect(integrity=False)
            finding=self.finding(report,'ambiguous-lock');self.assertIsNone(finding['action'])
            outcome=manager.recover(['clear-stale-lock'])
        self.assertEqual(outcome['performed'],[]);self.assertIn('manually',outcome['refused'][0]['reason'])
        self.assertTrue(self.lock.exists())

    @WINDOWS
    def test_real_crashed_owner_is_diagnosed_stale_and_cleared_idempotently(self):
        code=HOLD.format(tools=str(TOOLS),root=str(self.root),exe=sys.executable)
        child=subprocess.Popen([sys.executable,'-c',code,'crash'],stdout=subprocess.PIPE,stdin=subprocess.PIPE,text=True)
        self.assertEqual(child.stdout.readline().strip(),'locked');child.wait(timeout=30);child.stdout.close();child.stdin.close()
        self.assertTrue(self.lock.exists(),'the killed owner left its lock behind')
        manager=self.manager(sys.executable)
        before=snapshot(self.root);report=manager.inspect(integrity=False)
        self.assertEqual(snapshot(self.root),before,'inspect changed the board')
        stale=self.finding(report,'stale-lock');self.assertEqual(stale['action'],'clear-stale-lock')
        self.assertEqual(stale['evidence']['pid_state'],'not-running');self.assertFalse(report['ok'])
        with self.assertRaises(ArchiveBusy) as busy:
            with manager.transaction():pass
        self.assertIn('inspect',str(busy.exception))
        outcome=manager.recover(['clear-stale-lock'])
        self.assertEqual([p['action'] for p in outcome['performed']],['clear-stale-lock']);self.assertEqual(outcome['refused'],[])
        self.assertFalse(self.lock.exists())
        again=manager.recover(['clear-stale-lock']);self.assertEqual((again['performed'],again['refused']),([],[]))
        with manager.transaction():pass

    @WINDOWS
    def test_live_owner_is_never_cleared_even_when_its_recorded_pid_is_dead(self):
        self.write_lock(pid=dead_pid());manager=self.manager(sys.executable)
        with self.lock.open('r+b'):  # a live owner keeps the file open, whatever the recorded pid says
            report=manager.inspect(integrity=False)
            self.assertEqual(self.codes(report),['lock-held'])
            outcome=manager.recover(['clear-stale-lock'])
            self.assertEqual(outcome['performed'],[]);self.assertIn('live process',outcome['refused'][0]['reason'])
            self.assertTrue(self.lock.exists())
        self.assertEqual(self.finding(manager.inspect(integrity=False),'stale-lock')['action'],'clear-stale-lock')
        self.assertEqual(len(manager.recover(['clear-stale-lock'])['performed']),1)

    @WINDOWS
    def test_a_recorded_pid_that_is_still_running_needs_the_exact_digest_to_override(self):
        meta=self.write_lock(pid=os.getpid());manager=self.manager(sys.executable)
        finding=self.finding(manager.inspect(integrity=False),'ambiguous-lock');self.assertTrue(finding['evidence']['needs_confirmation'])
        digest=finding['evidence']['confirm_sha256']
        self.assertEqual(manager.recover(['clear-stale-lock'])['performed'],[]);self.assertTrue(self.lock.exists())
        self.assertEqual(manager.recover(['clear-stale-lock'],confirm_lock_sha256='f'*64)['performed'],[]);self.assertTrue(self.lock.exists())
        done=manager.recover(['clear-stale-lock'],confirm_lock_sha256=digest)
        self.assertEqual(done['performed'][0]['token'],meta['token']);self.assertFalse(self.lock.exists())

    @WINDOWS
    def test_legacy_pid_lock_and_foreign_host_lock_require_confirmation_or_are_refused(self):
        manager=self.manager(sys.executable);self.lock.write_text(str(dead_pid()))
        finding=self.finding(manager.inspect(integrity=False),'ambiguous-lock')
        self.assertTrue(finding['evidence']['needs_confirmation'])
        self.assertEqual(manager.recover(['clear-stale-lock'])['performed'],[]);self.assertTrue(self.lock.exists())
        self.assertEqual(len(manager.recover(['clear-stale-lock'],confirm_lock_sha256=finding['evidence']['confirm_sha256'])['performed']),1)
        self.write_lock(pid=dead_pid(),host='some-other-host')
        digest=lock_facts(self.lock.read_bytes())['sha256']
        outcome=manager.recover(['clear-stale-lock'],confirm_lock_sha256=digest)
        self.assertEqual(outcome['performed'],[]);self.assertIn('another host',outcome['refused'][0]['reason']);self.assertTrue(self.lock.exists())

    @WINDOWS
    def test_a_manager_never_clears_its_own_held_lock(self):
        manager=self.manager(sys.executable)
        with manager.transaction():
            self.assertEqual(self.codes(manager.inspect(integrity=False)),['lock-held'])
            outcome=manager.recover(['clear-stale-lock']);self.assertIn('holds the lock',outcome['refused'][0]['reason'])
            self.assertTrue(self.lock.exists())


class PortableRefusalTests(BoardCase):
    """Run without 7z: the stand-in executable can never verify anything, so nothing may be published or removed."""
    def test_unprovable_candidates_and_pendings_are_untouched_and_reported(self):
        unknown=self.folder/'agent-board-2026-10.7z';unknown.write_bytes(b'user original archive')
        pending=self.folder/'.agent-board-2026-11.pending.7z';pending.write_bytes(b'interrupted')
        stray=self.folder/'notes.7z';stray.write_bytes(b'someone elses')
        manager=self.manager(sys.executable);before=snapshot(self.root)
        report=manager.inspect()
        self.assertEqual(snapshot(self.root),before)
        self.assertIsNone(self.finding(report,'unpublished-archive','agent-board-2026-10.7z')['action'])
        self.assertEqual(self.finding(report,'abandoned-pending-archive')['evidence']['state'],'incomplete')
        self.assertIsNone(self.finding(report,'unknown-archive','notes.7z')['action'])
        outcome=manager.recover(['all'])
        self.assertEqual(outcome['performed'],[]);self.assertTrue(outcome['refused'])
        self.assertEqual(snapshot(self.root),before)
        self.assertEqual(unknown.read_bytes(),b'user original archive');self.assertEqual(stray.read_bytes(),b'someone elses')
        self.assertEqual(pending.read_bytes(),b'interrupted');self.assertFalse(self.lock.exists())

    def test_unusable_catalogs_block_all_recovery_and_are_diagnosed(self):
        manager=self.manager(sys.executable);catalog=self.folder/CATALOG
        catalog.write_text('{ not json')
        before=snapshot(self.root);report=manager.inspect(integrity=False)
        self.assertEqual(self.finding(report,'catalog-unreadable')['severity'],'error');self.assertIn('old-catalog',self.codes(report))
        outcome=manager.recover(['all']);self.assertEqual(outcome['performed'],[]);self.assertIn('catalog unusable',outcome['refused'][0]['reason'])
        catalog.write_text(json.dumps(dict(schema='ach-board-monthly-catalog-v0',archives={})))
        report=manager.inspect(integrity=False);self.finding(report,'catalog-schema-unsupported')
        self.assertEqual(manager.recover(['adopt-archive'])['performed'],[])
        self.assertEqual(json.loads(catalog.read_text())['schema'],'ach-board-monthly-catalog-v0')

    def test_recovery_rejects_unknown_actions_and_requires_one(self):
        manager=self.manager(sys.executable)
        with self.assertRaisesRegex(ValueError,'at least one'):manager.recover([])
        with self.assertRaisesRegex(ValueError,'unknown recovery action'):manager.recover(['delete-everything'])

    def test_recovery_reports_a_busy_transaction_instead_of_overwriting_anything(self):
        holder=self.manager(sys.executable);other=self.manager(sys.executable);pending=self.folder/'.agent-board-2026-10.pending.7z'
        pending.write_bytes(b'x')
        with holder.transaction():
            outcome=other.recover(['remove-redundant-pending','promote-pending'])
        self.assertEqual(outcome['performed'],[]);self.assertIn('archive transaction',outcome['refused'][0]['reason'])
        self.assertEqual(pending.read_bytes(),b'x')

    def test_leftover_workspaces_and_catalog_fragments_are_reported_but_never_removed(self):
        (self.folder/'.pack-abc123').mkdir();(self.folder/'.pack-abc123'/'x').write_bytes(b'partial')
        fragment=self.folder/('.'+CATALOG+'.k3j2h');fragment.write_bytes(b'{"partial"')
        manager=self.manager(sys.executable);report=manager.inspect(integrity=False)
        self.assertEqual(self.finding(report,'leftover-workspace')['severity'],'info')
        self.assertEqual(self.finding(report,'catalog-temp-fragment')['severity'],'info');self.assertTrue(report['ok'])
        before=snapshot(self.root);manager.recover(['all']);self.assertEqual(snapshot(self.root),before)


@WINDOWS_ZIP
class RecoveryWithRealArchivesTests(BoardCase):
    def pack_first(self):
        manager=self.manager();manager.pack(self.plan);return manager

    def interrupt_pack(self,manager,plan,*,after_link=False,fail_catalog=False,fail_second_month=False):
        link=os.link;builds=[]
        def crash(source,destination):
            if after_link:link(source,destination)
            raise Crash()
        publish=archives.publish
        def fail_catalog_only(path,value):
            if Path(path).name==CATALOG:raise OSError('injected catalog publication failure')
            return publish(path,value)
        command=manager.command
        def fail_second(args,cwd=None):
            if args[0]=='a':
                builds.append(1)
                if len(builds)==2:raise ValueError('injected second-month failure')
            return command(args,cwd)
        if fail_catalog:
            with mock.patch.object(archives,'publish',side_effect=fail_catalog_only),self.assertRaisesRegex(OSError,'injected catalog'):manager.pack(plan)
        elif fail_second_month:
            with mock.patch.object(manager,'command',side_effect=fail_second),self.assertRaisesRegex(ValueError,'second-month'):manager.pack(plan)
        else:
            with mock.patch.object(archives.os,'link',side_effect=crash),self.assertRaises(Crash):manager.pack(plan)

    def test_second_month_failure_leaves_the_prior_generation_usable_and_the_new_archive_adoptable(self):
        manager=self.pack_first();catalog=self.folder/CATALOG;before=catalog.read_bytes()
        rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_second_month=True)
        self.assertEqual(catalog.read_bytes(),before,'the published catalog changed')
        self.assertEqual(manager.verify()['verified_files'],2)
        with self.assertRaisesRegex(ValueError,'destination already exists.*inspect'):manager.pack(plan)
        loose=self.loose_files();snap=snapshot(self.root);report=manager.inspect()
        self.assertEqual(snapshot(self.root),snap,'inspect is not read-only')
        unpublished=[f for f in report['findings'] if f['code']=='unpublished-archive']
        self.assertEqual(len(unpublished),1);self.assertEqual(unpublished[0]['action'],'adopt-archive')
        self.assertEqual(unpublished[0]['evidence']['structure'],'ok');self.assertEqual(unpublished[0]['evidence']['month'],'2026-10')
        self.assertIn('old-catalog',self.codes(report))
        done=manager.recover(['adopt-archive'])
        self.assertEqual([p['action'] for p in done['performed']],['adopt-archive']);self.assertEqual(done['refused'],[])
        self.assertEqual(done['verified']['verified_files'],3)
        self.assertEqual(self.loose_files(),loose,'recovery must not remove or change loose files')
        again=manager.recover(['all']);self.assertEqual((again['performed'],again['refused']),([],[]))
        self.assertTrue(manager.inspect()['ok'])
        self.assertEqual(manager.pack(plan)['verified_files'],4)   # the retried sweep resumes with the adopted generation
        self.assertEqual(manager.compact()['removed_files'],4)
        self.assertEqual(manager.restore(name='ACH-003-new.md')['restored_files'],1)

    def test_catalog_publication_failure_keeps_the_old_catalog_and_recovery_publishes_the_verified_archives(self):
        manager=self.pack_first();catalog=self.folder/CATALOG;before=catalog.read_bytes()
        rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_catalog=True)
        self.assertEqual(catalog.read_bytes(),before);self.assertEqual(manager.verify()['verified_files'],2)
        report=manager.inspect();self.assertEqual(len([f for f in report['findings'] if f['code']=='unpublished-archive']),2)
        done=manager.recover(['adopt-archive']);self.assertEqual(len(done['performed']),2)
        self.assertEqual(manager.verify()['verified_files'],4)
        self.assertEqual(len(json.loads(catalog.read_text())['retired_archives']),2)
        self.assertEqual(manager.recover(['all'])['performed'],[])
        self.assertEqual(manager.compact()['removed_superseded_archives'],2)

    def test_first_generation_catalog_failure_is_recovered_from_nothing(self):
        manager=self.manager();self.interrupt_pack(manager,self.plan,fail_catalog=True)
        self.assertFalse((self.folder/CATALOG).exists())
        report=manager.inspect();self.assertEqual(len([f for f in report['findings'] if f['code']=='unpublished-archive']),2)
        self.assertEqual(len(manager.recover(['all'])['performed']),2)
        self.assertEqual(manager.verify()['verified_files'],2);self.assertTrue((self.folder/'2026-10.md').exists())
        self.assertEqual(manager.compact()['removed_files'],2)

    def test_crash_before_publishing_a_pending_archive_is_promoted_then_adopted(self):
        manager=self.manager();self.interrupt_pack(manager,self.plan)
        pending=self.folder/'.agent-board-2026-10.pending.7z';self.assertTrue(pending.exists())
        with self.assertRaisesRegex(ValueError,'incomplete previous archive.*inspect'):manager.pack(self.plan)
        finding=self.finding(manager.inspect(),'abandoned-pending-archive')
        self.assertEqual((finding['evidence']['state'],finding['action']),('complete','promote-pending'))
        self.assertEqual(manager.recover(['promote-pending','adopt-archive'])['refused'],[])
        self.assertFalse(pending.exists());self.assertEqual(manager.verify()['months'],['2026-10'])
        self.assertEqual(manager.pack(self.plan)['verified_files'],2)

    def test_crash_after_linking_leaves_a_duplicate_pending_that_is_removed_after_the_archive_is_adopted(self):
        manager=self.manager();self.interrupt_pack(manager,self.plan,after_link=True)
        pending=self.folder/'.agent-board-2026-10.pending.7z';published=self.folder/'agent-board-2026-10.7z'
        self.assertTrue(pending.exists() and published.exists())
        finding=self.finding(manager.inspect(),'abandoned-pending-archive')
        self.assertEqual((finding['evidence']['state'],finding['action']),('duplicate','remove-redundant-pending'))
        done=manager.recover(['all'])
        self.assertEqual(sorted(p['action'] for p in done['performed']),['adopt-archive','remove-redundant-pending'])
        self.assertFalse(pending.exists());self.assertTrue(published.exists());self.assertEqual(manager.verify()['verified_files'],1)
        self.assertEqual(manager.recover(['all'])['performed'],[])

    def test_promotion_never_overwrites_an_unknown_destination(self):
        manager=self.manager();self.interrupt_pack(manager,self.plan)
        target=self.folder/'agent-board-2026-10.7z';target.write_bytes(b'user bytes')
        pending=self.folder/'.agent-board-2026-10.pending.7z';kept=pending.read_bytes()
        done=manager.recover(['all'])
        self.assertEqual(done['performed'],[]);self.assertTrue(any('already exists' in r['reason'] for r in done['refused']))
        self.assertEqual(target.read_bytes(),b'user bytes');self.assertEqual(pending.read_bytes(),kept)
        self.assertFalse((self.folder/CATALOG).exists())

    def test_incomplete_pending_is_deleted_only_with_the_operators_exact_digest(self):
        manager=self.manager();self.interrupt_pack(manager,self.plan)
        pending=self.folder/'.agent-board-2026-10.pending.7z';whole=pending.read_bytes()
        pending.write_bytes(whole[:len(whole)//2]);digest=sha(pending)
        finding=self.finding(manager.inspect(),'abandoned-pending-archive');self.assertEqual(finding['evidence']['state'],'incomplete')
        self.assertTrue(finding['evidence']['needs_confirmation']);self.assertEqual(finding['evidence']['confirm_sha256'],digest)
        self.assertEqual(manager.recover(['all'])['performed'],[]);self.assertTrue(pending.exists())
        wrong=manager.recover(['discard-pending'],confirm_discard={pending.name:'0'*64})
        self.assertEqual(wrong['performed'],[]);self.assertTrue(pending.exists())
        stranger=manager.recover(['discard-pending'],confirm_discard={'ACH-001-task.md':sha(self.folder/'ACH-001-task.md')})
        self.assertIn('not a pending archive',stranger['refused'][0]['reason']);self.assertTrue((self.folder/'ACH-001-task.md').exists())
        done=manager.recover(['discard-pending'],confirm_discard={pending.name:digest})
        self.assertEqual(done['performed'][0]['action'],'discard-pending');self.assertFalse(pending.exists())
        self.assertEqual(manager.pack(self.plan)['verified_files'],2)   # pack is unblocked

    def test_a_complete_pending_archive_cannot_be_discarded(self):
        manager=self.manager();self.interrupt_pack(manager,self.plan)
        pending=self.folder/'.agent-board-2026-10.pending.7z';digest=sha(pending)
        done=manager.recover(['discard-pending'],confirm_discard={pending.name:digest})
        self.assertEqual(done['performed'],[]);self.assertIn('promote it instead',done['refused'][0]['reason']);self.assertTrue(pending.exists())

    def test_ambiguous_corrupt_misnamed_and_unknown_archives_are_never_adopted(self):
        manager=self.pack_first();rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_second_month=True)
        candidate=next(self.folder.glob('agent-board-2026-10-*.7z'));good=candidate.read_bytes()
        catalog=(self.folder/CATALOG).read_bytes()
        # 1. corrupted payload bytes: the 7z test fails
        damaged=good[:len(good)//2];candidate.write_bytes(damaged)
        self.assertIsNone(self.finding(manager.inspect(),'unpublished-archive',candidate.name)['action'])
        done=manager.recover(['adopt-archive']);self.assertEqual(done['performed'],[]);self.assertEqual(candidate.read_bytes(),damaged)
        # 2. a valid archive under the wrong digest suffix
        wrong=self.folder/'agent-board-2026-10-0123456789abcdef.7z';wrong.write_bytes(good);candidate.unlink()
        done=manager.recover(['adopt-archive']);self.assertEqual(done['performed'],[]);self.assertIn('manifest digest',done['refused'][0]['reason'])
        # 3. two unpublished archives for one month are ambiguous, so neither is touched
        twin=self.folder/'agent-board-2026-10-fedcba9876543210.7z';twin.write_bytes(good)
        done=manager.recover(['adopt-archive']);self.assertEqual(done['performed'],[])
        self.assertEqual({r['subject'] for r in done['refused']},{wrong.name,twin.name})
        self.assertTrue(all('ambiguous' in r['reason'] for r in done['refused']))
        self.assertEqual((wrong.read_bytes(),twin.read_bytes()),(good,good));self.assertEqual((self.folder/CATALOG).read_bytes(),catalog)
        self.assertEqual(manager.verify()['verified_files'],2)

    def test_a_changed_loose_file_blocks_adoption_and_is_never_removed(self):
        manager=self.pack_first();rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_second_month=True)
        edited=self.folder/'ACH-003-new.md';edited.write_bytes(b'edited after the interrupted sweep');catalog=(self.folder/CATALOG).read_bytes()
        done=manager.recover(['all'])
        self.assertEqual(done['performed'],[]);self.assertIn('loose file differs',done['refused'][0]['reason'])
        self.assertEqual(edited.read_bytes(),b'edited after the interrupted sweep');self.assertEqual((self.folder/CATALOG).read_bytes(),catalog)
        self.assertTrue((self.folder/'ACH-001-task.md').exists() and (self.folder/'ACH-004-new.md').exists())

    def test_adoption_refuses_to_replace_history_it_does_not_extend(self):
        manager=self.pack_first();rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_second_month=True)
        candidate=next(self.folder.glob('agent-board-2026-10-*.7z'))
        # Publish a different generation first, then try to adopt the older unpublished one over it.
        other=self.write_plan([self.loose('ACH-005-other.md',b'other','2026-10')],'plan3.json')
        manager.pack(other)
        self.assertTrue(candidate.exists())
        done=manager.recover(['adopt-archive'])
        self.assertEqual(done['performed'],[]);self.assertIn('does not preserve published members',done['refused'][0]['reason'])
        self.assertEqual(manager.verify()['verified_files'],3)

    def test_inventories_are_refreshed_only_after_the_catalog_verifies(self):
        manager=self.pack_first();month=self.folder/'2026-10.md';text=month.read_text(encoding='utf-8')
        month.write_text('stale',encoding='utf-8');(self.folder/'2026-11.md').unlink()
        report=manager.inspect();self.finding(report,'stale-inventory');self.finding(report,'missing-inventory');self.assertIn('old-catalog',self.codes(report))
        done=manager.recover(['refresh-inventories']);self.assertEqual(done['performed'][0]['subject'],'2026-10,2026-11')
        self.assertEqual(month.read_text(encoding='utf-8'),text);self.assertTrue(manager.inspect()['ok'])
        self.assertEqual(manager.recover(['refresh-inventories'])['performed'],[])
        (self.folder/'agent-board-2026-11.7z').write_bytes(b'corrupt');month.write_text('stale',encoding='utf-8')
        done=manager.recover(['refresh-inventories']);self.assertEqual(done['performed'],[]);self.assertEqual(month.read_text(encoding='utf-8'),'stale')

    def test_missing_or_changed_published_archives_are_diagnosed_as_errors_and_nothing_is_repaired(self):
        manager=self.pack_first();archive=self.folder/'agent-board-2026-10.7z';kept=archive.read_bytes()
        archive.write_bytes(kept+b'x');self.assertEqual(self.finding(manager.inspect(),'catalog-archive-changed')['severity'],'error')
        archive.write_bytes(kept);archive.rename(archive.with_name('gone.bin'))
        self.assertEqual(self.finding(manager.inspect(),'catalog-archive-missing')['severity'],'error')
        before=snapshot(self.root);manager.recover(['all']);self.assertEqual(snapshot(self.root),before)

    def test_recovery_after_every_interruption_keeps_changed_loose_files_and_is_idempotent(self):
        manager=self.pack_first();rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_catalog=True)
        note=self.folder/'user-notes.md';note.write_bytes(b'my unrelated notes')
        before=self.loose_files()
        manager.recover(['all']);manager.recover(['all'])
        after=self.loose_files()
        self.assertEqual(before,after);self.assertEqual(note.read_bytes(),b'my unrelated notes')
        self.assertFalse(self.lock.exists())

    def test_cli_inspect_and_recover_round_trip_on_a_temporary_board(self):
        manager=self.pack_first();rows,plan=self.second_plan();self.interrupt_pack(manager,plan,fail_second_month=True)
        command=[sys.executable,'-B',str(TOOLS/'board_archives.py'),'--root',str(self.root),'--seven-zip',ZIP]
        inspect=subprocess.run([*command,'inspect'],capture_output=True,text=True,timeout=300)
        self.assertEqual(inspect.returncode,1,inspect.stderr);report=json.loads(inspect.stdout);self.assertTrue(report['read_only'])
        self.assertIn('unpublished-archive',[f['code'] for f in report['findings']])
        missing=subprocess.run([*command,'recover'],capture_output=True,text=True,timeout=60);self.assertEqual(missing.returncode,2)
        done=subprocess.run([*command,'recover','--action','all'],capture_output=True,text=True,timeout=300)
        self.assertEqual(done.returncode,0,done.stderr);self.assertEqual(json.loads(done.stdout)['performed'][0]['action'],'adopt-archive')
        clean=subprocess.run([*command,'inspect','--no-integrity'],capture_output=True,text=True,timeout=300)
        self.assertEqual(clean.returncode,0,clean.stdout)


if __name__=='__main__':unittest.main()
