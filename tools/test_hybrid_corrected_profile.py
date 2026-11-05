"""Corrected launch controls; preparation and fake children only, no World."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import test_prepare_hybrid_training as profiles
import test_hybrid_launcher as launcher
import test_procedural_training as batches


class CorrectedProfile(unittest.TestCase):
    def test_prepared_profile_records_explicit_cohort_temperature_and_new_panel(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, actor = profiles.PrepareTests().fixture(tmp)
            out = Path(tmp) / 'corrected'
            before = {str(p): p.read_bytes() for p in source.rglob('*') if p.is_file()}
            with patch.object(profiles.prepare.legacy, 'select_source', return_value=(source, {}, source/'checkpoint.json', actor, 'unused')):
                profile = profiles.prepare.prepare_profile(
                    source, out, pipeline_sampling='preselected_cohort_v1',
                    sampling_temperature=1.0, seed=20261031, panel_cases=32)
            self.assertEqual(profile['pipeline_sampling']['mode'], 'preselected_cohort_v1')
            self.assertEqual(profile['pipeline_sampling']['failure_policy'], 'halt_pipeline_v1')
            self.assertEqual(profile['sampling_temperature'], 1.0)
            self.assertEqual((profile['seed'], profile['panel_cases']), (20261031, 32))
            self.assertEqual(before, {str(p): p.read_bytes() for p in source.rglob('*') if p.is_file()})
            for name, digest in profiles.prepare.read(out/'ready-sha256.json').items():
                self.assertEqual(profiles.sha(out/name), digest)

    def test_launcher_passes_corrected_controls_and_refuses_batch_mode(self):
        profile = dict(trainer='trainer', catalog='catalog', pools='pools', sampling_config='sampling',
            seed=7, workers=32, update_episodes=32, panel_cases=32, job_seconds=1800,
            evaluation_interval_seconds=60, sampling_temperature=1.0,
            pipeline_sampling=dict(mode='preselected_cohort_v1', failure_policy='halt_pipeline_v1', max_attempts=2))
        command = launcher.launch.launch_arguments(profile, Path('out'), 'actor', 'cutoff', 'hybrid')
        for flag, expected in [('--pipeline-sampling', 'preselected_cohort_v1'),
                               ('--cohort-failure-policy', 'halt_pipeline_v1'),
                               ('--cohort-max-attempts', '2'), ('--sampling-temperature', '1.0')]:
            self.assertIn(flag, command)
            self.assertEqual(command[command.index(flag)+1], expected)
        with self.assertRaisesRegex(ValueError, 'cohort.*hybrid|pipeline workers'):
            launcher.launch.launch_arguments(profile, Path('out'), 'actor', 'cutoff', 'batch')

    def test_invalid_temperature_or_sampling_mode_refuses_before_publication(self):
        for options in [dict(sampling_temperature=0), dict(sampling_temperature=float('nan')),
                        dict(pipeline_sampling='typo'), dict(panel_cases=3)]:
            with self.subTest(options=options), tempfile.TemporaryDirectory() as tmp:
                source, _ = profiles.PrepareTests().fixture(tmp)
                out = Path(tmp)/'new'
                with self.assertRaises(ValueError):
                    profiles.prepare.prepare_profile(source, out, **options)
                self.assertFalse(out.exists())

    def test_temperature_is_bound_to_every_generated_batch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = batches.ProceduralTraining().prepare_controls(
                Path(tmp), Mock(returncode=2, stdout='', stderr='unsupported'), sampling_temperature=1.0)
            campaign = batches.nightly.Campaign(root)
            try:
                def build(folder, *args, **kwargs):
                    folder.mkdir()
                    batches.nightly.persist(folder/'manifest.json', {})
                    return {'cases': [], 'outputs': {}}
                campaign.generator = Mock()
                campaign.generator.build.side_effect = build
                campaign.status = Mock()
                for index in range(2):
                    campaign.state['next_batch'] = index
                    campaign.prepare_batch()
                    config = batches.nightly.read(campaign.state['pending']['config'])
                    self.assertEqual(config['sampling_temperature'], 1.0)
                self.assertEqual(campaign.plan['sampling_temperature'], 1.0)
            finally:
                campaign.lock.close()

    def test_absolute_cutoff_is_not_extended_by_setup_time(self):
        cutoff = '2026-10-31T07:00:00-07:00'
        first = launcher.launch.launch_cutoff(24, cutoff, now=1793426400)
        later = launcher.launch.launch_cutoff(24, cutoff, now=1793430000)
        self.assertEqual(first, later)
        self.assertEqual(launcher.launch.owned.parse_deadline(first),
                         launcher.launch.owned.parse_deadline(cutoff))

    def test_corrected_controls_survive_repreparation_when_not_overridden(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, actor = profiles.PrepareTests().fixture(tmp)
            profile = profiles.prepare.read(source/'profile.json')
            profile['pipeline_sampling'] = dict(schema_version=1, mode='preselected_cohort_v1',
                                                failure_policy='halt_pipeline_v1', max_attempts=2)
            profile['sampling_temperature'] = 1.0
            profiles.write(source/'profile.json', profile)
            ready = profiles.prepare.read(source/'ready-sha256.json')
            ready['profile.json'] = profiles.sha(source/'profile.json')
            profiles.write(source/'ready-sha256.json', ready)
            with patch.object(profiles.prepare.legacy, 'select_source', return_value=(source, {}, source/'checkpoint.json', actor, 'unused')):
                copied = profiles.prepare.prepare_profile(source, Path(tmp)/'copied')
            self.assertEqual(copied['pipeline_sampling'], profile['pipeline_sampling'])
            self.assertEqual(copied['sampling_temperature'], 1.0)


if __name__ == '__main__':
    unittest.main()
