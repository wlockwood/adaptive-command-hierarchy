#!/usr/bin/env python3
"""Create a self-contained referee inspector from a sampled defense experiment."""
import argparse
import json
from pathlib import Path

HTML = r'''<!doctype html>
<html lang="en"><meta charset="utf-8"><title>ACH defense template inspector</title>
<style>
body{margin:0;background:#101820;color:#e4edf2;font:15px system-ui}header{padding:18px 24px;background:#1b2b37}h1{font-size:20px;margin:0 0 12px}button,input{accent-color:#62ccb3}button{padding:7px 16px;background:#244b50;color:white;border:1px solid #62ccb3;border-radius:5px}main{display:flex;gap:20px;padding:20px}canvas{width:min(74vw,1000px);height:auto;background:#17242a;border:1px solid #456;touch-action:none}aside{max-width:320px;line-height:1.5}pre{white-space:pre-wrap;font:13px ui-monospace}#time{width:55vw}small{color:#a7bdc8}.key{display:inline-block;width:10px;height:10px;border-radius:50%;margin-right:6px}@media(max-width:850px){main{flex-direction:column}canvas{width:100%}aside{max-width:none}}
</style>
<header><h1 id="title">ACH defense template inspector</h1><button id="play">Play</button>
<label>Time <input id="time" type="range" min="0" value="0" step="1"></label> <span id="clock"></span></header>
<main><canvas id="map" width="1000" height="800" aria-label="Referee terrain and defense trajectories"></canvas>
<aside><b>Referee view</b><p>Public terrain and metal deposits; all units are shown. This diagnostic view does not feed the attacker policy.</p>
<p><span class="key" style="background:#62ccb3"></span>Defenses / extractors<br><span class="key" style="background:#ef8c7c"></span>Attackers<br><span class="key" style="background:#f1cb65"></span>Metal deposits</p>
<p id="provenance"></p><p>Click a unit to inspect its firing range. Range circles are nominal catalog ranges; they do not prove a clear shot.</p><pre id="selection"></pre><pre id="metrics"></pre></aside></main>
<script id="data" type="application/json">__PAYLOAD__</script><script>
'use strict';
const D=JSON.parse(document.getElementById('data').textContent),M=D.map,R=D.result,C=D.catalog.unit_catalog;
const cv=document.getElementById('map'),g=cv.getContext('2d'),slider=document.getElementById('time');
cv.height=Math.round(cv.width*M.depth/M.width);const scale=cv.width/M.width;
const frames=R.frames;if(!frames.length)throw Error('No sampled frames: rerun with --sample-stride 30');
slider.max=frames.length-1;document.getElementById('title').textContent=R.case_id+' — '+D.request.mission.kind;
const prov=M.ach_provenance||M.provenance||{};
document.getElementById('provenance').textContent=prov.native_engine_parity_claimed===false?'Archive terrain and metal; movement masks are approximate.':(M.map_name.startsWith('SYNTHETIC')?'Controlled synthetic terrain and metal.':'Imported map; inspect acquisition provenance.');
document.getElementById('metrics').textContent=JSON.stringify({fitness_qualified:R.fitness_qualified,installed_cost:R.defense_cost,attacker_losses:R.attacker_losses,extractors:R.extractors.map(e=>({node:e.node_index,metal:e.metal_generated,survived:e.survived})),breakthroughs:R.breakthroughs,denial_seconds:R.denial_seconds,shots:R.defense_shots,shots_lower_bound:R.defense_shots_lower_bound,route_stalls:R.route_stalled_attackers},null,2);
const bg=document.createElement('canvas');bg.width=cv.width;bg.height=cv.height;const b=bg.getContext('2d'),H=M.heights;
let lo=Infinity,hi=-Infinity;for(const h of H.values){lo=Math.min(lo,h);hi=Math.max(hi,h);}
for(let z=0;z<H.rows-1;z++)for(let x=0;x<H.cols-1;x++){const h=H.values[z*H.cols+x],v=(h-lo)/Math.max(1,hi-lo);b.fillStyle=`rgb(${30+v*75},${48+v*75},${45+v*60})`;b.fillRect(x*H.step_x*scale,z*H.step_z*scale,Math.ceil(H.step_x*scale)+1,Math.ceil(H.step_z*scale)+1);}
const layer=M.passability.find(p=>p.movement_class===D.request.movement_class);if(layer){b.fillStyle='#02070b88';for(let z=0;z<layer.rows;z++)for(let x=0;x<layer.cols;x++)if(!layer.passable[z*layer.cols+x])b.fillRect(x*layer.cell_size_x*scale,z*layer.cell_size_z*scale,Math.ceil(layer.cell_size_x*scale)+1,Math.ceil(layer.cell_size_z*scale)+1);}
let selected=null,playing=false,last=0;
function draw(){const f=frames[+slider.value];g.drawImage(bg,0,0);const q=D.request.mission;
if(q.kind==='deny_region'){g.strokeStyle='#cc93fa';g.lineWidth=2;g.strokeRect(q.min[0]*scale,q.min[1]*scale,(q.max[0]-q.min[0])*scale,(q.max[1]-q.min[1])*scale);}
M.metal_nodes.forEach((n,i)=>{g.fillStyle='#f1cb65';g.beginPath();g.arc(n.x*scale,n.z*scale,5,0,Math.PI*2);g.fill();g.font='12px system-ui';g.fillText(`${i}: ${(n.yield_value*(C[D.request.extractor_definition]?.extracts_metal||.001)).toFixed(2)}/s`,n.x*scale+8,n.z*scale-9);});
for(const u of f.units){const d=C[u.definition],x=u.position[0]*scale,z=u.position[1]*scale;g.strokeStyle=u.side===0?'#62ccb3':u.side===1?'#ef8c7c':'#9eacb3';g.fillStyle=g.strokeStyle;g.lineWidth=2;
if(d?.is_building){const fp=d.footprint||[2,2],w=fp[1]*16*scale,h=fp[0]*16*scale;g.strokeRect(x-w/2,z-h/2,w,h);}else{g.beginPath();g.arc(x,z,Math.max(3,(d?.simulation?.radius||8)*scale),0,Math.PI*2);g.stroke();}
if(u.entity===selected){const weapons=d?.simulation?.weapons||[],range=Math.max(0,...weapons.map(w=>w.range));g.globalAlpha=.3;g.beginPath();g.arc(x,z,range*scale,0,Math.PI*2);g.stroke();g.globalAlpha=1;document.getElementById('selection').textContent=JSON.stringify(u,null,2);}}
document.getElementById('clock').textContent=(f.tick/30).toFixed(1)+' seconds · tick '+f.tick;}
slider.oninput=draw;cv.onclick=e=>{const rect=cv.getBoundingClientRect(),x=(e.clientX-rect.left)/rect.width*M.width,z=(e.clientY-rect.top)/rect.height*M.depth;let best=null,distance=Infinity;for(const u of frames[+slider.value].units){const dist=Math.hypot(u.position[0]-x,u.position[1]-z);if(dist<distance){best=u;distance=dist;}}selected=distance<80?best.entity:null;draw();};
document.getElementById('play').onclick=()=>{playing=!playing;document.getElementById('play').textContent=playing?'Pause':'Play';};
function animate(t){if(playing&&t-last>120){last=t;if(+slider.value<frames.length-1){slider.value=+slider.value+1;draw();}else{playing=false;document.getElementById('play').textContent='Play';}}requestAnimationFrame(animate);}draw();requestAnimationFrame(animate);
</script></html>'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--input', type=Path, required=True)
    parser.add_argument('--result', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    request = json.loads(args.input.read_bytes())
    result = json.loads(args.result.read_bytes())
    if not result.get('frames'):
        parser.error('result has no frames; evaluate with --sample-stride 30')
    def load(name):
        path = Path(request[name])
        return json.loads((path if path.is_absolute() else args.input.parent/path).read_bytes())
    payload = json.dumps(dict(request=request, result=result, map=load('map_path'), catalog=load('catalog_path')),
                         ensure_ascii=True, allow_nan=False).replace('<', '\\u003c').replace('&', '\\u0026')
    with args.out.open('x', encoding='utf-8', newline='\n') as output:
        output.write(HTML.replace('__PAYLOAD__', payload))
    print(args.out.resolve())


if __name__ == '__main__':
    main()
