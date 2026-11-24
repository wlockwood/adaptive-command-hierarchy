import copy
import math
import struct
import unittest

from opening_config_consumption import normalize_consumed_actor_parameters


def config(value=0.0009999982):
    return {'investment_policy': None, 'investment_policy_per_side': [
        {'behavior': 'greedy', 'seed': 123, 'model': {'feature_schema': 'schema',
         'input_names': ['a'], 'action_names': ['defer'], 'hidden': 0, 'parameters': [value]}}, None],
        'starting_resources': {'metal': 1000, 'energy': 1000}}


class ConsumptionTests(unittest.TestCase):
    def test_native_widened_f32_consumes_the_same_actor_without_mutating_either_input(self):
        expected=config();actual=copy.deepcopy(expected)
        actual['investment_policy_per_side'][0]['model']['parameters'][0]=0.000999998184852302
        before=copy.deepcopy((expected,actual))
        self.assertNotEqual(actual,expected)
        self.assertEqual(normalize_consumed_actor_parameters(expected,actual),expected)
        self.assertEqual((expected,actual),before)

    def test_one_f32_bit_of_actual_drift_is_refused(self):
        expected=config();actual=config()
        bits=struct.unpack('<I',struct.pack('<f',expected['investment_policy_per_side'][0]['model']['parameters'][0]))[0]
        actual['investment_policy_per_side'][0]['model']['parameters'][0]=struct.unpack('<f',struct.pack('<I',bits+1))[0]
        with self.assertRaises(ValueError):normalize_consumed_actor_parameters(expected,actual)

    def test_bool_nonfinite_overflow_missing_and_wrong_count_are_refused(self):
        expected=config()
        for values in ([True],[math.nan],[math.inf],[1e300],[],[0.,0.],['0.0009999982'],None):
            with self.subTest(values=values):
                actual=config();actual['investment_policy_per_side'][0]['model']['parameters']=values
                with self.assertRaises(ValueError):normalize_consumed_actor_parameters(expected,actual)

    def test_metadata_resources_and_unrelated_parameters_remain_strict_for_the_caller(self):
        expected=config();actual=config()
        actual['investment_policy_per_side'][0]['model']['feature_schema']='wrong'
        actual['investment_policy_per_side'][0]['seed']=124
        actual['starting_resources']['metal']=1001
        actual['other']={'parameters':[0.12949877977371216]}
        normalized=normalize_consumed_actor_parameters(expected,actual)
        self.assertEqual(normalized,actual)
        self.assertNotEqual(normalized,expected)

    def test_signed_zero_is_preserved_by_bits(self):
        with self.assertRaises(ValueError):normalize_consumed_actor_parameters(config(-0.),config(0.))

    def test_teacher_without_an_actor_keeps_the_original_strict_config_path(self):
        expected=config()
        expected['investment_policy_per_side'][0]={'behavior':'teacher','seed':123}
        self.assertEqual(normalize_consumed_actor_parameters(expected,expected),expected)


if __name__=='__main__':unittest.main()
