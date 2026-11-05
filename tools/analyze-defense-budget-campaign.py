"""Analyze frozen campaign evidence without executing trials or editing logs."""
import argparse
import json

from defense_budget_analysis import analyze_campaign, write_analysis


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('run',help='Campaign directory containing receipt, plan and worker result logs')
    parser.add_argument('--output',required=True,help='Fresh analysis directory outside the evidence run')
    parser.add_argument('--plan',help='Explicit frozen plan; must match the run receipt hash')
    parser.add_argument('--allow-partial',action='store_true',help='Explicitly permit missing durable results')
    parser.add_argument('--cost-band-step',type=float,default=.1)
    parser.add_argument('--plot',action='store_true',help='Export exemplar PNG when matplotlib is installed')
    args = parser.parse_args()
    result = analyze_campaign(args.run,allow_partial=args.allow_partial,plan_path=args.plan,
                              band_step=args.cost_band_step)
    result = write_analysis(result,args.output,plot=args.plot)
    print(json.dumps({k:result[k] for k in ('complete','full_campaign_complete','attempted_calls',
                                          'planned_calls','distinct_request_count','plot_status')}))


if __name__ == '__main__':
    main()
