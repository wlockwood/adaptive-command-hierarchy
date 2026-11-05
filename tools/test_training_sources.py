import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import training_sources as sources


def put(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding='utf-8')
    return path


class SourceSelection(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.prepared = self.root / 'ready'
        self.trainer = self.root / 'trainer.exe'
        self.catalog = self.root / 'catalog.json'
        self.trainer.write_bytes(b'qualified trainer')
        self.catalog.write_bytes(b'qualified catalog')
        self.actor = dict(schema_version=1, feature_schema='ach-platoon-features-v3',
                          input_names=['a', 'b'], action_names=['direct', 'screen', 'pincer', 'regroup'],
                          hidden=2, parameters=[0.0] * 18)
        self.profile = dict(trainer=str(self.trainer), catalog=str(self.catalog),
                            actor_contract={k: self.actor[k] for k in ['feature_schema', 'input_names', 'action_names']},
                            lineage_prepared_dirs=[str(self.prepared)], history_root=str(self.root / 'history'))

    def run_fixture(self, name, timestamp, score, *, partial=False, role='training'):
        root = self.root / name
        identity = hashlib.sha256(json.dumps(['pipeline', 3], ensure_ascii=True).encode()).hexdigest()
        model = put(root / 'candidates' / identity / 'actor.json', self.actor)
        case = put(root / 'panel/case.json', dict(map_path='map.json', catalog_path='catalog.json'))
        (root/'panel/catalog.json').write_bytes(self.catalog.read_bytes())
        put(root / 'panel/map.json', {})
        trainer=root/'frozen/trainer.exe';trainer.parent.mkdir(parents=True);trainer.write_bytes(self.trainer.read_bytes())
        ids = dict(trainer_sha256=sources.sha(self.trainer), catalog_sha256=sources.sha(self.catalog),
                   feature_identity='ach-platoon-features-v3', reward_identity='resource_value_v1')
        plan = dict(schema_version=1, created_utc=timestamp, role=role,
                    trainer=str(trainer), identities=ids,
                    panel=[dict(id='a', seed=1, scenario=str(case)), dict(id='b', seed=2, scenario=str(case))])
        plan['frozen_sha256']={str(p):sources.sha(p)for p in [case,root/'panel/map.json',root/'panel/catalog.json',trainer]}
        put(root / 'plan.json', plan)
        put(root / 'state.json', dict(stage='stopped', plan_sha256=sources.sha(root / 'plan.json')))
        candidate = dict(id=identity, branch='pipeline', version=3, actor=str(model),
                         actor_sha256=sources.sha(model), checkpoint=None,
                         status='evaluating' if partial else 'qualified', mean_score=score,
                         results={k: dict(score=score, success=True, native_ticks=1,
                                          policy_sha256=sources.sha(model), resource_valid=True,
                                          outcome_valid=True, reward_profile='resource_value_v1', side=0, seed=1 if k=='a' else 2)
                                  for k in (['a'] if partial else ['a', 'b'])})
        put(root / 'registry.json', dict(schema=1, panel_ids=['a', 'b'], candidates={identity: candidate}))
        put(self.prepared / 'launches' / name / 'launch.json', dict(output=str(root)))
        return root, model

    def test_newest_compatible_session_then_best_score_not_global_score(self):
        self.run_fixture('old', '2026-10-26T00:00:00+00:00', 999)
        new, model = self.run_fixture('new', '2026-10-27T00:00:00+00:00', 100)
        result = sources.select_source(self.profile, self.prepared)
        self.assertEqual(Path(result['source_campaign']), new)
        self.assertEqual(Path(result['actor_path']), model)
        self.assertEqual(result['mode'], 'warm_start')
        self.assertEqual(result['optimizer_state'], 'fresh')

    def test_partial_and_qualification_sessions_are_not_winners(self):
        old, _ = self.run_fixture('old', '2026-10-26T00:00:00+00:00', 20)
        self.run_fixture('partial', '2026-10-27T00:00:00+00:00', 999, partial=True)
        self.run_fixture('smoke', '2026-10-28T00:00:00+00:00', 999, role='qualification')
        self.assertEqual(Path(sources.select_source(self.profile, self.prepared)['source_campaign']), old)

    def test_equal_session_timestamps_do_not_compare_scores_between_panels(self):
        self.run_fixture('a', '2026-10-27T00:00:00+00:00', 999)
        chosen,_=self.run_fixture('z', '2026-10-27T00:00:00+00:00', 1)
        self.assertEqual(Path(sources.select_source(self.profile,self.prepared)['source_campaign']),chosen)

    def test_known_history_cannot_silently_fall_back_when_weights_missing(self):
        _, model = self.run_fixture('gone', '2026-10-26T00:00:00+00:00', 10)
        model.unlink()
        with self.assertRaisesRegex(ValueError, 'available|compatible|missing'):
            sources.select_source(self.profile, self.prepared)

    def test_source_hash_and_runtime_identity_are_checked(self):
        root, model = self.run_fixture('tampered', '2026-10-26T00:00:00+00:00', 10)
        model.write_bytes(b'changed')
        with self.assertRaises(ValueError):
            sources.select_source(self.profile, self.prepared)
        put(model, self.actor)
        self.catalog.write_bytes(b'changed current catalog')
        with self.assertRaises(ValueError):
            sources.select_source(self.profile, self.prepared)

    def test_explicit_model_validates_contract_and_finite_parameters(self):
        model = put(self.root / 'chosen.json', self.actor)
        self.assertEqual(sources.select_source(self.profile, self.prepared, source_model=model)['mode'], 'explicit_warm_start')
        bad = dict(self.actor, parameters=[float('nan')] * 18)
        put(model, bad)
        with self.assertRaises(ValueError):
            sources.select_source(self.profile, self.prepared, source_model=model)

    def test_readiness_source_selection_does_not_write_any_files(self):
        self.run_fixture('only', '2026-10-26T00:00:00+00:00', 20)
        before = {str(p): sources.sha(p) for p in self.root.rglob('*') if p.is_file()}
        sources.select_source(self.profile, self.prepared)
        self.assertEqual(before, {str(p): sources.sha(p) for p in self.root.rglob('*') if p.is_file()})

    def test_baseline_requires_explicit_choice_after_history(self):
        self.run_fixture('only', '2026-10-26T00:00:00+00:00', 20)
        baseline = put(self.root / 'baseline.json', self.actor)
        self.profile['baseline_actor'] = str(baseline)
        result = sources.select_source(self.profile, self.prepared, baseline=True)
        self.assertEqual(result['mode'], 'baseline')

    def test_compacted_history_remains_a_verified_source(self):
        from training_history import preview_run,apply_preview
        root,model=self.run_fixture('archived','2026-10-27T00:00:00+00:00',30)
        controller=put(root/'frozen/controller.py',{'frozen':True})
        plan=sources.read(root/'plan.json');plan.update(controller=str(controller),batch_workers=2,pipeline_workers=2,
            deadline_epoch=0,frozen_sha256={**plan['frozen_sha256'],str(controller):sources.sha(controller)})
        put(root/'plan.json',plan)
        put(root/'state.json',dict(stage='stopped',stop_reason='deadline',active={},plan_sha256=sources.sha(root/'plan.json')))
        history=Path(self.profile['history_root'])
        apply_preview(preview_run(root,history),history)
        self.assertFalse((root/'state.json').exists())
        result=sources.select_source(self.profile,self.prepared)
        self.assertEqual(result['version'],3)
        self.assertTrue(Path(result['actor_path']).is_relative_to(history))

    def test_all_corrupt_archives_do_not_silently_use_baseline(self):
        history=Path(self.profile['history_root'])
        put(history/'sessions/corrupt/index.json',{'bad':'archive'})
        put(self.prepared/'launches/known/launch.json',{'output':str(self.root/'known-history')})
        self.profile['baseline_actor']=str(put(self.root/'baseline.json',self.actor))
        with self.assertRaisesRegex(ValueError,'known history'):
            sources.select_source(self.profile,self.prepared)

    def test_unrelated_history_does_not_block_genuine_first_initialization(self):
        from unittest.mock import patch
        history=Path(self.profile['history_root'])
        put(history/'sessions/foreign/index.json',{'foreign':True})
        self.profile['baseline_actor']=str(put(self.root/'baseline.json',self.actor))
        with patch('training_history.archive_candidates',return_value=[{'run':str(self.root/'other-lineage')}]):
            self.assertEqual(sources.select_source(self.profile,self.prepared)['mode'],'first_initialization')

    def test_changed_frozen_panel_bytes_cannot_keep_old_evaluation_scores(self):
        root,_=self.run_fixture('changedpanel','2026-10-27T00:00:00+00:00',30)
        put(root/'panel/map.json',{'changed':True})
        with self.assertRaisesRegex(ValueError,'compatible|frozen|changed'):
            sources.select_source(self.profile,self.prepared)

    def test_interrupted_future_deadline_is_not_a_completed_source(self):
        old,_=self.run_fixture('old','2026-10-26T00:00:00+00:00',20)
        new,_=self.run_fixture('recoverable','2026-10-27T00:00:00+00:00',30)
        plan=sources.read(new/'plan.json');plan['deadline_epoch']=32503680000;put(new/'plan.json',plan)
        put(new/'state.json',dict(stage='stopped',stop_reason='interrupted',plan_sha256=sources.sha(new/'plan.json')))
        self.assertEqual(Path(sources.select_source(self.profile,self.prepared)['source_campaign']),old)

    def test_unrelated_archive_cannot_replace_this_profiles_lineage(self):
        from unittest.mock import patch
        root,actor=self.run_fixture('known','2026-10-26T00:00:00+00:00',20)
        history=Path(self.profile['history_root']);history.mkdir()
        unrelated=dict(id='foreign',branch='pipeline',version=500,actor=str(actor),actor_sha256=sources.sha(actor),
            checkpoint=None,mean_score=999,completed_utc='2026-10-29T00:00:00+00:00',panel_identity='other',
            run=str(self.root/'unrelated'),status='qualified',role='training',**sources.expected_identities(self.profile))
        with patch('training_history.archive_candidates',return_value=[unrelated]):
            self.assertEqual(Path(sources.select_source(self.profile,self.prepared)['source_campaign']),root)

    def test_warm_started_incumbent_is_kept_when_every_new_actor_regresses(self):
        root,actor=self.run_fixture('warm','2026-10-27T00:00:00+00:00',5)
        registry=sources.read(root/'registry.json');candidate=next(iter(registry['candidates'].values())).copy()
        identity=hashlib.sha256(json.dumps(['pipeline',0],ensure_ascii=True).encode()).hexdigest()
        candidate.update(id=identity,version=0,mean_score=20)
        candidate['results']={k:dict(v,score=20)for k,v in candidate['results'].items()}
        registry['candidates'][identity]=candidate;put(root/'registry.json',registry)
        plan=sources.read(root/'plan.json');plan.update(initial_policy_sha256=sources.sha(actor),source_selection={'mode':'warm_start'})
        put(root/'plan.json',plan);put(root/'state.json',dict(stage='stopped',plan_sha256=sources.sha(root/'plan.json')))
        self.assertEqual(sources.select_source(self.profile,self.prepared)['version'],0)


if __name__ == '__main__':
    unittest.main()
