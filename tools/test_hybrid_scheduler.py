"""Scheduling invariants independent of native match duration."""
import unittest
from hybrid_scheduler import SlotBudget, PipelineQueue


class HybridScheduler(unittest.TestCase):
    def test_finished_match_frees_only_its_slot_and_can_be_replaced(self):
        budget=SlotBudget({'batch':16,'pipeline':16})
        budget.acquire('batch','batch',16)
        for i in range(16):budget.acquire(str(i),'pipeline')
        budget.release('3');budget.acquire('replacement','pipeline')
        self.assertEqual(budget.used('pipeline'),16);self.assertEqual(budget.used(),32)
        self.assertEqual(len(budget.jobs),17)
        with self.assertRaises(ValueError):budget.acquire('extra','pipeline')

    def test_update_and_evaluation_count_against_same_budget(self):
        budget=SlotBudget({'batch':2,'pipeline':2});budget.acquire('match','pipeline')
        budget.acquire('update','pipeline')
        with self.assertRaises(ValueError):budget.acquire('eval','pipeline')
        budget.release('match');budget.acquire('eval','pipeline')
        self.assertEqual(budget.used('pipeline'),2)

    def test_completion_threshold_does_not_wait_for_specific_matches(self):
        q=PipelineQueue('snapshot0','hash0',target=2)
        for job in ['fast0','replacement0']:self.assertTrue(q.complete(job,'hash0',job+'.json',100))
        self.assertTrue(q.can_update())
        self.assertEqual(q.begin_update(),['fast0.json','replacement0.json'])
        self.assertFalse(q.can_update())
        # Other old matches may finish while the learner runs.
        q.complete('slow1','hash0','slow1.json',200)
        q.commit_update('snapshot1','hash1',1)
        self.assertEqual(q.state['updates'],1);self.assertEqual(q.state['used_episodes'],2)
        self.assertEqual(q.state['discarded_experiences'],1)
        self.assertFalse(q.complete('slow2','hash0','slow2.json',200))
        self.assertEqual(q.state['discarded_experiences'],2)
        self.assertEqual(q.state['ready'],[])

    def test_queue_is_bounded_and_state_resumes_without_replaying_update(self):
        q=PipelineQueue('snapshot0','hash0',target=2)
        for i in range(20):q.complete(str(i),'hash0',str(i)+'.json',1)
        self.assertLessEqual(len(q.state['ready']),4)
        q.begin_update();state=q.snapshot()
        restored=PipelineQueue.from_state(state)
        self.assertFalse(restored.can_update())
        restored.commit_update('snapshot1','hash1',1)
        with self.assertRaises(ValueError):restored.commit_update('snapshot1','hash1',1)
        self.assertEqual(q.state['version'],0)

    def test_duplicate_results_and_wrong_version_do_not_supply_learning(self):
        q=PipelineQueue('snapshot0','hash0',target=2)
        q.complete('a','hash0','a.json',1)
        with self.assertRaises(ValueError):q.complete('a','hash0','a.json',1)
        self.assertFalse(q.complete('b','wrong','b.json',1))
        self.assertFalse(q.can_update())


if __name__=='__main__':unittest.main()
