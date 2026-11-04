#!/usr/bin/env python3
"""Serve the local defense workshop; no native battle runs until Test is clicked."""
import argparse
import json
from pathlib import Path
from defense_workshop_server import ROOT,WorkshopService,create_server


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle',type=Path,default=ROOT/'runs/defense-workshop-inputs-v1/bundle.json')
    parser.add_argument('--data',type=Path,default=ROOT/'runs/defense-workshop')
    parser.add_argument('--executable',type=Path,default=ROOT/'runs/defense-budget-native-v9/ach-defense-template.exe')
    parser.add_argument('--port',type=int,default=8877)
    parser.add_argument('--check-only',action='store_true')
    args=parser.parse_args()
    app=WorkshopService(args.bundle,args.data,args.executable)
    if args.check_only:
        print(json.dumps(dict(ready=True,cases=len(app.bundle['cases']),units=len(app.bundle['units']),input_files=len(app.input_hashes))))
        app.close();return
    server=create_server(app,port=args.port)
    print(f'Defense workshop: http://127.0.0.1:{server.server_port}',flush=True)
    print(f'Examples and wave evidence: {app.data}',flush=True)
    try:server.serve_forever()
    except KeyboardInterrupt:pass
    finally:server.server_close();app.close()


if __name__=='__main__':main()
