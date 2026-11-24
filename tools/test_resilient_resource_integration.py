"""Launcher admission/cleanup controls with no worker or training execution."""
import contextlib
import io
import json
import os
from pathlib import Path
import tempfile
import types
import unittest
from unittest import mock

import resilient_training as launcher
import resilient_training_process as processes
import training_resource_claims as claims


class ResourceIntegrationTests(unittest.TestCase):
    def setUp(self):
        self.folder=tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.root=Path(self.folder.name)
        self.profile=self.root/'profile.json'
        self.profile.write_text(json.dumps({'entry':str(Path(launcher.__file__).resolve()),
                                         'output_parent':str(self.root/'output')}))
        self.args=types.SimpleNamespace(profile=self.profile,hours=1,check_only=False)
        self.releases=[];self.requests=[];self.stopped=False
        self.cleaned=True;self.constructor_failure=False;self.preparation_failure=False
        self.stop_failure=False
        self.worker_kwargs=[]

    def exercise(self):
        outer=self

        @contextlib.contextmanager
        def hold(request,*,release_when):
            outer.requests.append(request)
            try:yield object()
            finally:outer.releases.append(release_when())

        def prepare(args):
            if outer.preparation_failure:raise RuntimeError('preparation failed')
            args.out.mkdir(parents=True)
            (args.out/'contract.json').write_text('{}')

        class Worker:
            def __init__(self,*args,**kwargs):
                outer.worker_kwargs.append(kwargs)
                if outer.constructor_failure:raise RuntimeError('ambiguous spawn')
                self.cleaned=False
            def poll(self):return 0
            def stop(self):
                outer.stopped=True
                if outer.stop_failure:raise RuntimeError('cleanup interrupted')
                self.cleaned=outer.cleaned

        service=types.SimpleNamespace(hold=hold)
        parser=types.SimpleNamespace(parse_args=lambda values:types.SimpleNamespace(out=Path(values[0])))
        with contextlib.ExitStack() as stack:
            stack.enter_context(mock.patch.object(launcher,'profile_report',return_value={
                'ready':True,'problems':[],'controls':{'workers':2},'cap_bytes':1024**2}))
            stack.enter_context(mock.patch.object(launcher,'profile_arguments',side_effect=lambda p,h,r:[str(r)]))
            stack.enter_context(mock.patch.object(launcher,'parser',return_value=parser))
            stack.enter_context(mock.patch.object(launcher,'prepare',side_effect=prepare))
            stack.enter_context(mock.patch.object(launcher,'check',return_value={
                'readiness_problems':[],'controls':{'final_deadline':1000}}))
            stack.enter_context(mock.patch.object(claims,'ClaimService',return_value=service))
            stack.enter_context(mock.patch.object(claims,'default_registry_root',return_value=self.root/'claims'))
            stack.enter_context(mock.patch.dict(os.environ,{'ACH_CODE_ROOT':str(self.root/'code')}))
            stack.enter_context(mock.patch.object(processes,'OwnedProcess',Worker))
            stack.enter_context(mock.patch('subprocess.Popen',side_effect=AssertionError('no actual child')))
            stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
            return launcher.launch_profile(self.args)

    def test_success_releases_only_after_owned_cleanup(self):
        self.assertEqual(self.exercise(),0)
        self.assertTrue(self.stopped)
        self.assertEqual(self.releases,[True])
        self.assertEqual(len(self.requests),1)
        request=self.requests[0]
        self.assertEqual(request.workers,2)
        self.assertEqual(request.outputs[0].remaining_bytes,1024**2)

    def test_preparation_failure_releases_without_starting_worker(self):
        self.preparation_failure=True
        with self.assertRaisesRegex(RuntimeError,'preparation failed'):self.exercise()
        self.assertFalse(self.stopped)
        self.assertEqual(self.releases,[True])

    def test_unknown_owned_cleanup_retains_capacity_and_no_terminal_claim(self):
        self.cleaned=False
        with self.assertRaisesRegex(RuntimeError,'cleanup unknown'):self.exercise()
        self.assertEqual(self.releases,[False])
        self.assertFalse(list((self.root/'output').glob('*/status.json')))

    def test_interrupted_cleanup_retains_capacity(self):
        self.stop_failure=True
        with self.assertRaisesRegex(RuntimeError,'cleanup interrupted'):self.exercise()
        self.assertEqual(self.releases,[False])

    def test_constructor_failure_retains_uncertain_capacity(self):
        self.constructor_failure=True
        with self.assertRaisesRegex(RuntimeError,'ambiguous spawn'):self.exercise()
        self.assertEqual(self.releases,[False])
        self.assertFalse(self.stopped)

    def test_check_only_never_claims_or_prepares(self):
        self.args.check_only=True
        self.assertEqual(self.exercise(),0)
        self.assertEqual(self.requests,[])
        self.assertFalse((self.root/'output').exists())

    def test_future_frozen_script_closure_contains_resource_claim_service(self):
        self.assertIn('training_resource_claims.py',launcher.script_files())

    def test_outer_launcher_forwards_canonical_code_anchor_to_frozen_entry(self):
        profile=json.loads(self.profile.read_text())
        profile['entry']=str(self.root/'frozen/scripts/resilient_training.py')
        self.profile.write_text(json.dumps(profile))
        self.assertEqual(self.exercise(),0)
        self.assertEqual(self.requests,[])
        self.assertEqual(self.worker_kwargs[0]['env']['ACH_CODE_ROOT'],str(self.root/'code'))

    def test_unconfigured_frozen_claim_refuses_implicit_profile_local_registry(self):
        with mock.patch.object(launcher.storage,'configured_data_root',return_value=None), \
             mock.patch.dict(os.environ,{},clear=True), \
             mock.patch.object(claims,'ClaimService',side_effect=AssertionError('no registry before proof')):
            with self.assertRaisesRegex(ValueError,'shared.*registry'):
                launcher.resource_claim(self.profile,self.root/'out',
                                        {'controls':{'workers':2},'cap_bytes':1024},
                                        {'confirmed':True})

    def test_canonical_anchor_resolves_same_registry_from_distinct_frozen_modules(self):
        # Explicitly exercise an unconfigured installation, independent of
        # whether the test's TEMP ancestor has a checkout storage.json.
        with mock.patch.dict(os.environ,{},clear=True), \
             mock.patch.object(launcher.storage,'_configuration',return_value=None):
            os.environ['ACH_CODE_ROOT']=str(self.root/'code')
            registries=[]
            for profile in ('profile-a','profile-b'):
                with mock.patch.object(launcher.storage,'__file__',
                                       str(self.root/profile/'frozen/scripts/ach_data_paths.py')):
                    registries.append(claims.default_registry_root())
            self.assertEqual(registries,[self.root/'code/runs/resource-claims']*2)


if __name__=='__main__':unittest.main()
