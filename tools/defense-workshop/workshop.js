'use strict';

// Pure layout helpers also run in Node; the browser app has no build dependency.
function costOf(defenders, units) {
  const catalog = new Map(units.map(u => [u.id, u]));
  return defenders.reduce((sum, d) => {
    const c = catalog.get(d.definition)?.cost || {};
    sum.metal += Number(c.metal || 0); sum.energy += Number(c.energy || 0);
    sum.build_work += Number(c.build_work || 0);
    sum.resource_value = sum.metal + sum.energy / 60;
    return sum;
  }, {metal:0, energy:0, resource_value:0, build_work:0});
}
function snapPosition(position, footprint = [2,2]) {
  return position.map((v,i) => { const offset = footprint[i] % 2 ? 8 : 0; return Math.round((v-offset)/16)*16+offset; });
}
function orientedFootprint(unit, facing) {
  const fp = unit?.footprint || [2,2];
  return facing === 'east' || facing === 'west' ? [fp[1],fp[0]] : fp;
}
function footprintBox(defender, unit) {
  const fp = orientedFootprint(unit, defender.facing);
  return {min:defender.position.map((v,i)=>v-fp[i]*8),max:defender.position.map((v,i)=>v+fp[i]*8)};
}
function overlap(a,b) { return a.min[0]<b.max[0] && a.max[0]>b.min[0] && a.min[1]<b.max[1] && a.max[1]>b.min[1]; }
function terrainHeight(map,position) {
  const g=map.heights,fx=Math.max(0,Math.min(g.cols-1,(position[0]-(g.origin_x || 0))/g.step_x)),fz=Math.max(0,Math.min(g.rows-1,(position[1]-(g.origin_z || 0))/g.step_z));
  const x0=Math.floor(fx),z0=Math.floor(fz),x1=Math.min(x0+1,g.cols-1),z1=Math.min(z0+1,g.rows-1),tx=fx-x0,tz=fz-z0;
  const a=g.values[z0*g.cols+x0]*(1-tx)+g.values[z0*g.cols+x1]*tx,b=g.values[z1*g.cols+x0]*(1-tx)+g.values[z1*g.cols+x1]*tx;return a*(1-tz)+b*tz;
}
function terrainPreview(map,box) {
  const heights=[];for(let z=Math.trunc(box.min[1]);z<box.max[1];z+=16)for(let x=Math.trunc(box.min[0]);x<box.max[0];x+=16)heights.push(terrainHeight(map,[x+8,z+8]));
  return {slope:(Math.max(...heights)-Math.min(...heights))/Math.hypot(box.max[0]-box.min[0],box.max[1]-box.min[1])};
}
function parseLayout(text) {
  const object = JSON.parse(text), layout = object.layout || object;
  if (layout.schema_version !== 1 || !layout.case_id || !['armada','cortex'].includes(layout.faction) || !Array.isArray(layout.defenders)) throw Error('Choose a version 1 workshop layout or saved example JSON.');
  if (layout.defenders.length > 2000) throw Error('Layout contains too many defenses (maximum 2,000).');
  for (const d of layout.defenders) {
    if (!Array.isArray(d.position) || d.position.length !== 2 || !d.position.every(v=>typeof v==='number' && Number.isFinite(v))) throw Error('Every defense position must contain two finite coordinates.');
    if (typeof d.definition !== 'string' || !['north','east','south','west'].includes(d.facing)) throw Error('Every defense needs a definition and north/east/south/west facing.');
  }
  return layout;
}
function layoutFingerprint(layout) { return JSON.stringify(layout); }
function replayScene(layout,scenario,request=null,{mode='survival',assessment=null}={}) {
  const denial=(request?request.mission?.kind:scenario.mission?.kind || scenario.mission)==='deny_region',region_label=denial?'DENY THIS REGION':'SAMPLED FOOTHOLD AREA';
  if(request)return {region:denial?request.mission:mode==='outpost'?assessment?.context?.region || null:null,region_label,protected_nodes:request.protected_nodes || [],extractor_radius:request.extractor_radius,attackers:request.attackers || [],attack_goal:request.attack_goal};
  return {region:denial || mode==='outpost'?(layout.region || scenario.region):null,region_label,protected_nodes:layout.protected_nodes || scenario.protected_nodes || [],extractor_radius:scenario.extractor_radius,attackers:scenario.attackers || [],attack_goal:scenario.attack_goal};
}
function evaluationWaveTotal(settings={}) { return (Math.floor(((settings.max_percent || 50)-50)/10)+1)*(settings.approaches?.length || 1); }
function durationTicks(seconds) {
  const n=Number(seconds);if(!Number.isFinite(n)||n<1||n>600)throw Error('Set the duration to 1–600 seconds.');
  return Math.round(n*30);
}
function testWorkload(settings={}) {
  const levels=Math.floor(((settings.max_percent || 50)-50)/10)+1,approaches=settings.mode==='outpost'?(settings.approaches || ['registered']).length:1,trials=levels*approaches;
  return {levels,approaches,trials,battles:trials*2,maximum:settings.mode!=='outpost'&&settings.stop_on_break!==false};
}
function quickTestSettings(settings={}) { return {...settings,max_percent:50,max_ticks:1800,approaches:['registered']}; }
function tourStep(index,action,count) { return action==='close'?-1:action==='start'?0:action==='back'?Math.max(0,index-1):index+1>=count?-1:index+1; }
function outpostSettings(mode,approaches,hold,stop) {
  if(!['survival','outpost'].includes(mode))throw Error('Choose survival or outpost assessment.');
  if(!approaches.length || approaches.some(a=>!['registered','opposite','left','right'].includes(a)))throw Error('Select at least one public-terrain approach.');
  if(!Number.isFinite(hold)||hold<1||hold>60)throw Error('Set the sampled hold window to 1–60 seconds.');
  return {mode,approaches,occupation_seconds:hold,stop_on_break:mode==='outpost'?false:stop};
}
function assessmentMethodSupported(report) { return report?.method_id==='outpost-v1-goal-confirmation-losses'; }
function frontierPoints(report,goal) {
  if(!assessmentMethodSupported(report))return [];
  return ['defended','bare'].flatMap(side=>(report?.goals?.[goal]?.[side] || []).filter(p=>p.qualified!==false&&[p.committed_resource_value,p.loss_resource_value,p.time_seconds].every(v=>typeof v==='number'&&Number.isFinite(v))).map(p=>({...p,side})));
}
if (typeof module !== 'undefined' && module.exports) module.exports = {costOf,snapPosition,footprintBox,overlap,parseLayout,layoutFingerprint,terrainPreview,replayScene,evaluationWaveTotal,outpostSettings,frontierPoints,assessmentMethodSupported,durationTicks,testWorkload,quickTestSettings,tourStep};

if (typeof document !== 'undefined') (() => {
  const $ = id => document.getElementById(id), canvas = $('map-canvas'), ctx = canvas.getContext('2d');
  const S = {bootstrap:null,map:null,case:null,layout:null,units:[],catalog:new Map(),tool:null,facing:'north',selected:-1,history:[],view:{scale:1,x:0,y:0},pointer:null,drag:null,terrain:null,mask:null,mapToken:0,job:null,evalFingerprint:null,saveId:null,replay:null,frame:0,playing:false,pollTimer:null,replayToken:0,ready:false,comparison:null,comparisonToken:0};
  const fmt = (n,d=0) => Number(n || 0).toLocaleString(undefined,{maximumFractionDigits:d});
  const clone = o => JSON.parse(JSON.stringify(o));
  function message(text,error=false) { $('message').textContent=text; $('message').classList.toggle('error',error); $('message').hidden=!text; }
  async function api(path,body) {
    let response;
    try { response=await fetch(path,{method:body===undefined?'GET':'POST',headers:body===undefined?{}:{'Content-Type':'application/json'},body:body===undefined?undefined:JSON.stringify(body)}); }
    catch (_) { throw Error('Cannot reach the local workshop. Check that the Python server is still running, then retry.'); }
    let result; try { result=await response.json(); } catch (_) { throw Error(`The local server returned an unreadable response (${response.status}).`); }
    if(!response.ok) throw Error(typeof result.error==='string'?result.error:JSON.stringify(result.error || result.errors || `Request failed (${response.status})`));
    return result;
  }
  const safely = fn => async (...args) => { try { await fn(...args); } catch(e) { message(e.message,true); } };
  const tourSteps=[
    ['case-select','Choose your challenge','Choose a battlefield and mission, then a faction. Changing a challenge starts a fresh draft. The tour itself keeps your layout and settings.'],
    ['palette','Place a defense','Choose a palette card, then click the map. Escape returns to selection. Select a defense to inspect or drag it; R rotates, Delete removes, Undo restores. Gold rings protect extractors. A purple denial area must stay clear in Survival; the Outpost foothold area measures a sampled clearing-and-hold window.'],
    ['quick-test-button','Start with a small test','Choose Survival or Outpost first. Quick first test applies a 50% ceiling, 60-second duration and Registered approach only. Read the workload below it, then choose Test defense when ready. Nothing runs automatically.'],
    ['replay-title','Read evidence and replay','After a test, choose a wave to open its recorded replay. Outcomes without sufficient evidence remain unknown. Outpost results show observed attacker successes and assumptions, not a guaranteed defense score.'],
    ['save-button','Keep a demonstration','Name and save your example. The status distinguishes a draft, a saved immutable example and edits needing a new copy. Export JSON for a portable copy. Open a saved example to restore it; compare matching Outpost evidence without replacing your layout.']
  ];
  let tourIndex=-1,tourFocus=null;
  function showTour(action){
    document.querySelectorAll('.tour-highlight').forEach(el=>el.classList.remove('tour-highlight'));
    if(action==='start')tourFocus=[$('tour-button'),$('first-use-tour')].includes(document.activeElement)?document.activeElement:$('tour-button');
    tourIndex=tourStep(tourIndex,action,tourSteps.length);$('tour-panel').hidden=tourIndex<0;
    if(tourIndex<0){tourFocus?.focus();return;}
    const [id,title,detail]=tourSteps[tourIndex],target=$(id);target.classList.add('tour-highlight');target.scrollIntoView({block:'center',behavior:'instant'});
    $('tour-progress').textContent=`STEP ${tourIndex+1} OF ${tourSteps.length}`;$('tour-title').textContent=title;$('tour-detail').textContent=detail;$('tour-back').disabled=tourIndex===0;$('tour-next').textContent=tourIndex===tourSteps.length-1?'Finish':'Next';$('tour-next').focus({preventScroll:true});
  }
  $('tour-button').onclick=$('first-use-tour').onclick=()=>showTour('start');$('tour-back').onclick=()=>showTour('back');$('tour-next').onclick=()=>showTour('next');$('tour-close').onclick=()=>showTour('close');
  try{$('first-use').hidden=localStorage.getItem('ach-workshop-intro-dismissed')==='1';}catch(_){}
  $('dismiss-first-use').onclick=()=>{$('first-use').hidden=true;try{localStorage.setItem('ach-workshop-intro-dismissed','1');}catch(_){}};
  document.addEventListener('keydown',e=>{if(tourIndex>=0&&e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();showTour('close');}},true);
  function errorsText(errors) { return (errors || []).map(e=>typeof e==='string'?e:e.message || JSON.stringify(e)).join('\n'); }
  function markEdited() {
    S.comparison=null;S.comparisonToken++;$('assessment-panel').hidden=true;$('comparison-result').replaceChildren();$('compare-button').disabled=true;
    S.evalFingerprint=null;if(S.saveId)S.saveState='edited'; S.saveId=null; S.replay=null; S.playing=false; S.replayToken++;
    $('play-button').disabled=true; $('play-button').textContent='▶ Play'; $('replay-slider').disabled=true; $('exit-replay').hidden=true;
    $('replay-title').textContent='Test a layout to inspect the fight'; $('replay-tick').textContent='—';
    $('replay-detail').textContent='Sampled referee view · all units visible · not attacker perception.';
    const status=$('evaluation-status'); status.textContent=S.job?'Layout edited · previous test is stale':'Untested layout'; status.className=`evaluation-status${S.job?' stale':''}`;
    $('waves').querySelectorAll('.wave').forEach(w=>w.classList.remove('active'));
    $('save-status').textContent=S.saveState==='edited'?'Edited · save a new copy':'Draft · not saved';$('save-status').className='save-status draft';
  }
  function edit(fn) { S.history.push(clone(S.layout)); if(S.history.length>100)S.history.shift(); fn(); markEdited(); update(); }
  function update() {
    if(!S.layout)return;
    $('save-status').textContent=S.saveId?'Saved immutable example':S.saveState==='edited'?'Edited · save a new copy':'Draft · not saved';
    $('save-status').className='save-status '+(S.saveId?'saved':'draft');
    renderTestPlan();
    $('undo-button').disabled=!S.history.length; $('evaluate-button').disabled=!S.layout.defenders.length || activeJob() || !S.ready;
    const c=costOf(S.layout.defenders,S.units), budget=S.layout.budget || S.case.budget || {};
    $('resource-value').replaceChildren(document.createTextNode(fmt(c.resource_value,1)+' ')); const small=document.createElement('small');small.textContent='M + E/60';$('resource-value').append(small);
    $('cost-detail').textContent=`${fmt(c.metal)} metal · ${fmt(c.energy)} energy${budget.resource_value?` / ${fmt(budget.resource_value,1)} value cap`:''}`;
    $('build-work').textContent=fmt(c.build_work);$('work-detail').textContent=budget.build_work?`${fmt(budget.build_work)} work cap · separate from resource cost`:'Independent of resource value';
    for(const [id,key] of [['resource-meter','resource_value'],['work-meter','build_work']]) { $(id).style.width=Math.min(100,budget[key]?100*c[key]/budget[key]:0)+'%';$(id).style.background=budget[key]&&c[key]>budget[key]?'var(--red)':''; }
    $('defense-count').textContent=S.layout.defenders.length;
    $('tool-label').textContent=S.replay?'SAMPLED BATTLE REPLAY':S.tool?`PLACE ${S.catalog.get(S.tool)?.name || S.tool}`:'SELECT & MOVE';
    $('select-tool').classList.toggle('active',!S.tool);$('select-tool').setAttribute('aria-pressed',String(!S.tool));$('palette').querySelectorAll('button').forEach(b=>{b.classList.toggle('active',b.dataset.definition===S.tool);b.setAttribute('aria-pressed',String(b.dataset.definition===S.tool));});
    inspector(); draw();
  }
  function activeJob() { return S.job && ['queued','running'].includes(S.job.status); }
  function setTool(id) { S.tool=id;S.selected=-1;S.replay=null;S.playing=false;$('exit-replay').hidden=true;update(); }
  function palette() {
    const icons={llt:'⌁',mlt:'⦿',hlt:'╬',mrpc:'◈',teeth:'▴',wall:'▥',artillery:'↗'};
    $('palette').replaceChildren();
    for(const u of S.units.filter(u=>u.faction===S.layout.faction)) {
      const b=document.createElement('button');b.className='palette-card';b.dataset.definition=u.id;b.title=`${u.name}: ${fmt(u.cost.metal)} metal + ${fmt(u.cost.energy)} energy; ${fmt(u.cost.build_work)} work; nominal range ${fmt(u.range)}`;
      for(const [className,text] of [['unit-icon',icons[u.role] || '◇'],['unit-role',u.role==='artillery'?'STATIONARY':String(u.role).toUpperCase()],['unit-name',u.name],['unit-cost',`${fmt(u.cost.resource_value ?? u.cost.metal+u.cost.energy/60,1)} value · ${fmt(u.cost.build_work)} work`]]) { const span=document.createElement('span');span.className=className;span.textContent=text;b.append(span); }
      b.onclick=()=>setTool(S.tool===u.id?null:u.id);$('palette').append(b);
    }
  }
  function missionKind() { return typeof S.case?.mission==='object'?S.case.mission.kind:S.case?.mission; }
  function scenario() {
    $('scenario').replaceChildren();const h=document.createElement('h1');h.textContent=missionKind()==='deny_region'?'Hold the approach.':'Protect the metal income.';const p=document.createElement('p');
    const income=S.case.total_metal_per_second ?? S.case.display_metal_per_second;
    p.textContent=missionKind()==='deny_region'?'Keep attackers out of the marked region. Build a finished defense, then challenge it with fresh attack waves.':`Keep the outlined extractors alive${typeof income==='number'?` · ${fmt(income,2)} metal / second protected`:''}. Defend the income against the marked approach.`;
    const chip=document.createElement('span');chip.className='mission-chip';chip.textContent=missionKind()==='deny_region'?'REGION DENIAL':'EXTRACTOR PROTECTION';$('scenario').append(h,p,chip);$('map-title').textContent=S.case.title;
  }
  function inspector() {
    const wrap=$('selection-info'),d=S.layout.defenders[S.selected],u=d&&S.catalog.get(d.definition);wrap.replaceChildren();$('rotate-button').disabled=!d;$('delete-button').disabled=!d;
    if(!d) {
      wrap.textContent=S.tool?`${S.catalog.get(S.tool)?.name} ready. Click a valid footprint to place. Escape returns to selection.`:'Select a defense to inspect or drag it to move. Gold rings identify protected extractors.';
      if(S.layout.region && (missionKind()==='deny_region' || $('evaluation-mode').value==='outpost')) {
        wrap.append(textElement('p',missionKind()==='deny_region'?'Denial region':'Sampled foothold area: bounds used for the clearing-and-hold proxy.','hint'));
        const grid=document.createElement('div');grid.className='inspector-grid';
        for(const edge of ['min','max'])for(let axis=0;axis<2;axis++) { const label=document.createElement('label');label.textContent=`Region ${edge} ${axis===0?'X':'Z'}`;const input=document.createElement('input');input.type='number';input.value=S.layout.region[edge][axis];input.setAttribute('aria-label',label.textContent);input.onchange=()=>{const value=Number(input.value);if(!Number.isFinite(value)){message('Region coordinates must be finite numbers.',true);return;}edit(()=>S.layout.region[edge][axis]=value);};label.append(input);grid.append(label); }wrap.append(grid);
      }
      return;
    }
    const title=document.createElement('strong');title.className='inspector-name';title.textContent=u?.name || d.definition;wrap.append(title);
    for(const text of [`${fmt(u?.cost.metal)} M + ${fmt(u?.cost.energy)} E · ${fmt(u?.cost.build_work)} work`,`Footprint ${(u?.footprint || []).join(' × ')} source squares · ${d.facing}`,`Nominal range ${fmt(u?.range)}${u?.is_static_artillery?' · stationary conversion':''}`]){const span=document.createElement('span');span.className='inspector-stat';span.textContent=text;wrap.append(span);}
    const grid=document.createElement('div');grid.className='inspector-grid';
    for(let axis=0;axis<2;axis++) {const label=document.createElement('label');label.textContent=axis===0?'World X':'World Z';const input=document.createElement('input');input.type='number';input.step='16';input.value=d.position[axis];input.setAttribute('aria-label',label.textContent);input.onchange=()=>{const next=clone(d);next.position[axis]=Number(input.value);next.position=snapPosition(next.position,orientedFootprint(u,next.facing));const reason=placementReason(next,S.selected);if(reason){message(reason,true);inspector();return;}edit(()=>S.layout.defenders[S.selected]=next);};label.append(input);grid.append(label);}wrap.append(grid);
  }
  async function loadCase(id,layout=null) {
    const selected=S.bootstrap.cases.find(c=>c.id===id);if(!selected)throw Error(`Unknown challenge '${id}'. Choose an available scenario.`);
    const token=++S.mapToken;S.ready=false;S.case=selected;S.layout=layout || {schema_version:1,case_id:selected.id,faction:$('faction-select').value,name:'Untitled defense',notes:'',defenders:[]};
    if(!layout) {if(selected.protected_nodes)S.layout.protected_nodes=clone(selected.protected_nodes);if(selected.region)S.layout.region=clone(selected.region);}
    S.saveId=null;S.saveState='draft';S.selected=-1;S.tool=null;S.history=[];S.pointer=null;S.map=null;markEdited();$('case-select').value=id;$('faction-select').value=S.layout.faction;$('layout-name').value=S.layout.name || '';$('layout-notes').value=S.layout.notes || '';palette();scenario();update();$('map-loading').hidden=false;$('map-loading').textContent='Loading source terrain…';
    try { const map=await api('/api/maps/'+encodeURIComponent(selected.map_id));if(token!==S.mapToken)return;S.map=map;makeTerrain();S.ready=true;$('map-loading').hidden=true;focusTarget();update(); }
    catch(e){if(token===S.mapToken){$('map-loading').textContent='Terrain unavailable. Choose another challenge or reload to retry.';throw e;}}
  }
  function makeTerrain() {
    const m=S.map,h=m.heights || {},values=h.values || [], bg=document.createElement('canvas');bg.width=1000;bg.height=Math.max(1,Math.round(1000*m.depth/m.width));const b=bg.getContext('2d');b.fillStyle='#233a32';b.fillRect(0,0,bg.width,bg.height);
    let lo=Infinity,hi=-Infinity;for(const v of values){lo=Math.min(lo,v);hi=Math.max(hi,v);}const sx=bg.width/m.width,sz=bg.height/m.depth;
    for(let z=0;z<h.rows;z++)for(let x=0;x<h.cols;x++){const v=values[z*h.cols+x],n=(v-lo)/Math.max(1,hi-lo);const left=values[z*h.cols+Math.max(0,x-1)] ?? v,up=values[Math.max(0,z-1)*h.cols+x] ?? v,shade=Math.max(-16,Math.min(16,(left-v+up-v)*.15));b.fillStyle=v<0?`rgb(${31+n*20},${57+n*25},${67+n*25})`:`rgb(${53+n*63+shade},${72+n*61+shade},${53+n*42+shade})`;b.fillRect(((h.origin_x || 0)+x*h.step_x)*sx,((h.origin_z || 0)+z*h.step_z)*sz,Math.ceil(h.step_x*sx)+1,Math.ceil(h.step_z*sz)+1);}
    S.terrain=bg;S.mask=document.createElement('canvas');S.mask.width=bg.width;S.mask.height=bg.height;const mask=S.mask.getContext('2d');mask.fillStyle='#050f18a8';const layer=(m.passability || []).find(p=>p.movement_class==='ground') || (m.passability || [])[0];
    if(layer)for(let z=0;z<layer.rows;z++)for(let x=0;x<layer.cols;x++)if(!layer.passable[z*layer.cols+x])mask.fillRect(x*layer.cell_size_x*sx,z*layer.cell_size_z*sz,Math.ceil(layer.cell_size_x*sx)+1,Math.ceil(layer.cell_size_z*sz)+1);
  }
  function sizeCanvas(){const r=canvas.getBoundingClientRect(),dpr=window.devicePixelRatio || 1;canvas.width=Math.max(1,Math.round(r.width*dpr));canvas.height=Math.max(1,Math.round(r.height*dpr));ctx.setTransform(dpr,0,0,dpr,0,0);draw();}
  function fit(){if(!S.map)return;const r=canvas.getBoundingClientRect();S.view.scale=Math.min((r.width-70)/S.map.width,(r.height-85)/S.map.depth);S.view.x=(r.width-S.map.width*S.view.scale)/2;S.view.y=(r.height-S.map.depth*S.view.scale)/2;draw();}
  function currentScene(){return replayScene(S.layout,S.case,S.replay?.request,{mode:S.replay?S.replay.mode:$('evaluation-mode').value,assessment:S.replay?.assessment});}
  function focusTarget(){
    if(!S.map)return;
    const scene=currentScene(),points=[];
    if(scene.region)points.push(scene.region.min,scene.region.max);
    for(const index of scene.protected_nodes){const n=S.map.metal_nodes[index];if(n)points.push([n.x,n.z]);}
    if(S.case.anchor)points.push(S.case.anchor);
    for(const a of scene.attackers){const p=Array.isArray(a)?a:a.position;if(p && (!S.case.anchor || Math.hypot(p[0]-S.case.anchor[0],p[1]-S.case.anchor[1])<2000))points.push(p);}
    if(!points.length){fit();return;}
    const margin=220,min=[0,1].map(i=>Math.min(...points.map(p=>p[i]))-margin),max=[0,1].map(i=>Math.max(...points.map(p=>p[i]))+margin),r=canvas.getBoundingClientRect();
    S.view.scale=Math.min((r.width-80)/Math.max(800,max[0]-min[0]),(r.height-100)/Math.max(800,max[1]-min[1]),1);
    S.view.x=r.width/2-(min[0]+max[0])/2*S.view.scale;S.view.y=r.height/2-(min[1]+max[1])/2*S.view.scale;draw();
  }
  function world(point){return [(point[0]-S.view.x)/S.view.scale,(point[1]-S.view.y)/S.view.scale];}
  function screen(point){return [point[0]*S.view.scale+S.view.x,point[1]*S.view.scale+S.view.y];}
  function pointerPosition(e){const r=canvas.getBoundingClientRect();return [e.clientX-r.left,e.clientY-r.top];}
  function zoom(factor,point){if(!S.map)return;const r=canvas.getBoundingClientRect();point=point || [r.width/2,r.height/2];const before=world(point);S.view.scale=Math.max(.015,Math.min(4,S.view.scale*factor));S.view.x=point[0]-before[0]*S.view.scale;S.view.y=point[1]-before[1]*S.view.scale;draw();}
  function placementReason(d,ignore=-1) {
    const u=S.catalog.get(d.definition);if(!u)return 'This defense is not in the workshop catalog.';if(!d.position.every(Number.isFinite))return 'Enter finite map coordinates.';
    const box=footprintBox(d,u),m=S.map;if(!m)return 'Wait for the map to load.';
    if(box.min[0]<0 || box.min[1]<0 || box.max[0]>m.width || box.max[1]>m.depth)return 'Footprint extends beyond the map edge.';
    for(let i=0;i<S.layout.defenders.length;i++)if(i!==ignore && overlap(box,footprintBox(S.layout.defenders[i],S.catalog.get(S.layout.defenders[i].definition))))return 'Footprint overlaps another defense.';
    for(const idx of S.layout.protected_nodes || S.case.protected_nodes || []){const n=m.metal_nodes[idx];if(!n)continue;const radius=16,position=snapPosition([n.x,n.z],[2,2]);if(overlap(box,{min:[position[0]-radius,position[1]-radius],max:[position[0]+radius,position[1]+radius]}))return 'Leave room for the protected extractor.';}
    const water=(m.water_level || 0)-terrainHeight(m,d.position);if(u.max_water_depth!==null && Number.isFinite(u.max_water_depth) && water>u.max_water_depth+1e-6)return 'Terrain is deeper than this defense permits.';
    if(Number.isFinite(u.min_water_depth) && water<u.min_water_depth-1e-6)return 'This defense requires deeper water.';
    if(Number.isFinite(u.max_slope) && terrainPreview(m,box).slope>u.max_slope+1e-6)return 'Terrain appears too steep. Native validation is authoritative.';
    return null;
  }
  function ghost() {if(!S.pointer || !S.tool)return null;const u=S.catalog.get(S.tool);return {definition:S.tool,position:snapPosition(world(S.pointer),orientedFootprint(u,S.facing)),facing:S.facing};}
  function circle(position,radius,color,fill=false,dashed=false){const [x,z]=screen(position);ctx.beginPath();ctx.arc(x,z,Math.max(1,radius*S.view.scale),0,Math.PI*2);ctx.strokeStyle=color;ctx.lineWidth=1;ctx.setLineDash(dashed?[5,5]:[]);if(fill){ctx.fillStyle=color;ctx.fill();}else ctx.stroke();ctx.setLineDash([]);}
  function drawDefense(d,selected=false,preview=false,invalid=false){const u=S.catalog.get(d.definition),box=footprintBox(d,u),a=screen(box.min),b=screen(box.max);if($('show-ranges').checked && u?.range && (selected || preview || S.layout.defenders.length<18))circle(d.position,u.range,selected || preview?'#d4ead35c':'#9bd4b421');ctx.fillStyle=invalid?'#df7b7680':preview?'#b2eac770':'#18352de6';ctx.strokeStyle=invalid?'#ff9b8b':selected?'#edc975':preview?'#c6f5d7':'#a4d5b3';ctx.lineWidth=selected?2:1.4;ctx.fillRect(a[0],a[1],Math.max(4,b[0]-a[0]),Math.max(4,b[1]-a[1]));ctx.strokeRect(a[0],a[1],Math.max(4,b[0]-a[0]),Math.max(4,b[1]-a[1]));const p=screen(d.position),angle={north:-Math.PI/2,east:0,south:Math.PI/2,west:Math.PI}[d.facing];ctx.beginPath();ctx.moveTo(p[0],p[1]);ctx.lineTo(p[0]+Math.cos(angle)*10,p[1]+Math.sin(angle)*10);ctx.stroke();if(selected || preview){ctx.font='10px system-ui';ctx.fillStyle='#f1f6eb';ctx.fillText(u?.name || d.definition,p[0]+9,p[1]-10);}}
  function draw(){
    const r=canvas.getBoundingClientRect();ctx.clearRect(0,0,r.width,r.height);ctx.fillStyle='#10201e';ctx.fillRect(0,0,r.width,r.height);if(!S.map)return;const v=S.view;ctx.drawImage(S.terrain,v.x,v.y,S.map.width*v.scale,S.map.depth*v.scale);if($('show-mask').checked)ctx.drawImage(S.mask,v.x,v.y,S.map.width*v.scale,S.map.depth*v.scale);
    ctx.strokeStyle='#8aa48a77';ctx.lineWidth=1;ctx.strokeRect(v.x,v.y,S.map.width*v.scale,S.map.depth*v.scale);
    const scene=currentScene(),region=scene.region;if(region){const a=screen(region.min),b=screen(region.max);ctx.fillStyle='#b58ae51b';ctx.fillRect(a[0],a[1],b[0]-a[0],b[1]-a[1]);ctx.strokeStyle='#d3b3ee';ctx.setLineDash([7,4]);ctx.strokeRect(a[0],a[1],b[0]-a[0],b[1]-a[1]);ctx.setLineDash([]);ctx.fillStyle='#e0c7f8';ctx.font='10px system-ui';ctx.fillText(scene.region_label,a[0]+8,a[1]+17);}
    const protectedNodes=scene.protected_nodes;
    S.map.metal_nodes.forEach((n,i)=>{const p=screen([n.x,n.z]),protectedNode=protectedNodes.includes(i);circle([n.x,n.z],Math.max(4/v.scale,9),'#e8c977',true);if(protectedNode){circle([n.x,n.z],scene.extractor_radius || 24,'#f2d69c');circle([n.x,n.z],Math.max(12/v.scale,(scene.extractor_radius || 24)+9),'#e8c97766',false,true);}if(protectedNode || v.scale>.22){const entry=S.case.metal_income?.find(x=>x.node_index===i);ctx.fillStyle=protectedNode?'#ffe4a0':'#d6cb9b';ctx.font='10px system-ui';ctx.fillText(`${protectedNode?(missionKind()==='deny_region'?'EXTRACTOR ':'PROTECT '):''}#${i}${entry?` · ${fmt(entry.metal_per_second,2)} M/s`:''}`,p[0]+9,p[1]-9);}});
    const attackers=scene.attackers;for(const a of Array.isArray(attackers)?attackers:[]){const p=Array.isArray(a)?a:a.position;if(!p)continue;const [x,y]=screen(p);ctx.fillStyle='#ed9c88';ctx.beginPath();ctx.moveTo(x,y+7);ctx.lineTo(x-5,y-5);ctx.lineTo(x+5,y-5);ctx.closePath();ctx.fill();}
    if(scene.attack_goal){const p=Array.isArray(scene.attack_goal)?scene.attack_goal:scene.attack_goal.position;if(p){const [x,y]=screen(p);ctx.fillStyle='#efaa99';ctx.font='10px system-ui';ctx.fillText('ATTACK APPROACH',x+10,y-10);}}
    if(S.replay){const frame=S.replay.result.frames?.[S.frame];for(const u of frame?.units || []){const p=u.position;if(!p)continue;const color=u.side===0?'#a2e1ba':u.side===1?'#fa9b89':'#e3c375',def=S.catalog.get(u.definition);circle(p,Math.max(3.5/v.scale,def?.radius || 10),color,false);if(u.health!==undefined && u.health<=0){const q=screen(p);ctx.beginPath();ctx.moveTo(q[0]-4,q[1]-4);ctx.lineTo(q[0]+4,q[1]+4);ctx.stroke();}}}
    else{S.layout.defenders.forEach((d,i)=>drawDefense(S.drag?.index===i && S.drag.candidate?S.drag.candidate:d,i===S.selected,false,S.drag?.index===i && S.drag.reason));const candidate=ghost();if(candidate){const reason=placementReason(candidate);drawDefense(candidate,false,true,!!reason);$('placement-info').textContent=reason || 'Click to place · footprint clear (preview)';}else $('placement-info').textContent=S.drag?.reason || '';}
    $('map-scale').textContent=`${fmt(v.scale*100)}% · ${fmt(S.map.width)} × ${fmt(S.map.depth)} elmos`;
  }
  function hit(position){for(let i=S.layout.defenders.length-1;i>=0;i--){const d=S.layout.defenders[i],b=footprintBox(d,S.catalog.get(d.definition)),pad=5/S.view.scale;if(position[0]>=b.min[0]-pad && position[0]<=b.max[0]+pad && position[1]>=b.min[1]-pad && position[1]<=b.max[1]+pad)return i;}return -1;}
  canvas.addEventListener('pointerdown',e=>{
    if(!S.ready)return;canvas.focus();const point=pointerPosition(e);S.pointer=point;canvas.setPointerCapture(e.pointerId);
    if(S.replay || e.button===1 || e.button===2 || e.shiftKey){S.drag={kind:'pan',start:point,view:{...S.view}};return;}
    if(S.tool){const d=ghost(),reason=placementReason(d);if(reason){message(reason,true);return;}edit(()=>S.layout.defenders.push(d));return;}
    const index=hit(world(point));S.selected=index;S.drag=index>=0?{kind:'move',index,start:point,candidate:null,reason:null}:{kind:'pan',start:point,view:{...S.view}};update();
  });
  canvas.addEventListener('pointermove',e=>{S.pointer=pointerPosition(e);const p=world(S.pointer);$('pointer-info').textContent=`X ${fmt(p[0])} · Z ${fmt(p[1])} · wheel to zoom`;
    if(S.drag?.kind==='pan'){S.view.x=S.drag.view.x+S.pointer[0]-S.drag.start[0];S.view.y=S.drag.view.y+S.pointer[1]-S.drag.start[1];}
    if(S.drag?.kind==='move' && Math.hypot(S.pointer[0]-S.drag.start[0],S.pointer[1]-S.drag.start[1])>3){const d=clone(S.layout.defenders[S.drag.index]);d.position=snapPosition(p,orientedFootprint(S.catalog.get(d.definition),d.facing));S.drag.candidate=d;S.drag.reason=placementReason(d,S.drag.index);}draw();
  });
  canvas.addEventListener('pointerup',()=>{const drag=S.drag;S.drag=null;if(drag?.candidate){if(drag.reason)message(drag.reason,true);else edit(()=>S.layout.defenders[drag.index]=drag.candidate);}update();});
  canvas.addEventListener('pointercancel',()=>{S.drag=null;draw();});canvas.addEventListener('pointerleave',()=>{if(!S.drag){S.pointer=null;draw();}});canvas.addEventListener('contextmenu',e=>e.preventDefault());canvas.addEventListener('wheel',e=>{e.preventDefault();zoom(Math.exp(-e.deltaY*.0015),pointerPosition(e));},{passive:false});
  function rotate(){if(S.tool){S.facing=['north','east','south','west'][(['north','east','south','west'].indexOf(S.facing)+1)%4];draw();return;}if(S.selected<0)return;const d=clone(S.layout.defenders[S.selected]);d.facing=['north','east','south','west'][(['north','east','south','west'].indexOf(d.facing)+1)%4];d.position=snapPosition(d.position,orientedFootprint(S.catalog.get(d.definition),d.facing));const reason=placementReason(d,S.selected);if(reason){message(reason,true);return;}edit(()=>S.layout.defenders[S.selected]=d);}
  function remove(){if(S.selected>=0)edit(()=>{S.layout.defenders.splice(S.selected,1);S.selected=-1;});}
  function undo(){if(!S.history.length)return;S.layout=S.history.pop();S.selected=-1;$('layout-name').value=S.layout.name || '';$('layout-notes').value=S.layout.notes || '';markEdited();update();}
  async function validate(layout=S.layout){const result=await api('/api/validate',{layout:clone(layout)});if(!result.valid)throw Error(errorsText(result.errors) || 'Layout is invalid. Adjust placements and retry.');return result;}
  function adoptNormalized(snapshot,normalized){
    if(layoutFingerprint(S.layout)!==layoutFingerprint(snapshot))return false;
    if(layoutFingerprint(snapshot)!==layoutFingerprint(normalized)){S.layout=clone(normalized);markEdited();update();}
    return true;
  }
  async function refreshLibrary(){const r=await api('/api/examples');renderLibrary(r.examples || []);}
  function renderLibrary(examples){const selected=$('comparison-select').value;$('comparison-select').replaceChildren(new Option('Choose saved evidence…',''));for(const e of examples.filter(e=>e.has_assessment))$('comparison-select').append(new Option(e.name || e.layout?.name || e.id,e.id));$('comparison-select').value=selected;$('library').replaceChildren();if(!examples.length){const p=document.createElement('p');p.className='hint';p.textContent='No examples yet. Your first design starts here.';$('library').append(p);return;}for(const example of examples.slice().sort((a,b)=>(b.created_utc || '').localeCompare(a.created_utc || ''))){const b=document.createElement('button');b.dataset.example=example.id;const layout=example.layout || example;b.append(document.createTextNode(layout.name || example.name || 'Untitled defense'));const small=document.createElement('small');small.textContent=`${layout.faction || example.faction || ''} · ${example.defense_count ?? layout.defenders?.length ?? '?'} defenses · ${example.has_assessment?'outpost assessment':example.evaluated || example.evaluation?'with evidence':'draft'}`;b.append(small);b.onclick=safely(async()=>{const full=await api('/api/examples/'+encodeURIComponent(example.id));const imported=parseLayout(JSON.stringify(full)),checked=await validate(imported);await loadCase(checked.layout.case_id,checked.layout);if(full.evaluation?.assessment && !activeJob() && layoutFingerprint(checked.layout)===layoutFingerprint(full.layout)){applyEvaluationSettings(full.evaluation.settings || {});S.job={...full.evaluation,summary:{assessment:full.evaluation.assessment},layout:clone(checked.layout)};S.evalFingerprint=layoutFingerprint(S.layout);S.saveId=example.id;S.comparison=null;renderJob();update();message(`Loaded “${checked.layout.name || 'Untitled defense'}” with its saved outpost assessment. Editing the layout or settings makes this evidence stale.`);}else message(`Loaded “${checked.layout.name || 'Untitled defense'}”. Run a fresh test to evaluate changes.`);if(layoutFingerprint(S.layout)===layoutFingerprint(full.layout)){S.saveId=example.id;update();}});$('library').append(b);}}
  function setBusy(button,busy,label){button.disabled=busy;button.textContent=busy?'Working…':label;}
  $('save-button').onclick=safely(async()=>{if(!S.layout)return;const button=$('save-button'),before=clone(S.layout);setBusy(button,true,'Save example');try {const checked=await validate(before),snapshot=checked.layout;adoptNormalized(before,snapshot);const fingerprint=layoutFingerprint(snapshot),evaluationId=S.evalFingerprint===fingerprint?S.job?.id:null;const result=await api('/api/examples',{layout:snapshot,...(evaluationId?{evaluation_id:evaluationId}:{})});adoptNormalized(snapshot,result.layout);if(layoutFingerprint(S.layout)===layoutFingerprint(result.layout))S.saveId=result.id;await refreshLibrary();message(`Saved immutable example “${snapshot.name || 'Untitled defense'}”${result.evaluation?' with matching evaluation evidence':''}.${checked.warnings?.some(w=>String(w).includes('snapped'))?'\n'+errorsText(checked.warnings):''}`);}finally{setBusy(button,false,'Save example');update();}});
  $('validate-button').onclick=safely(async()=>{if(!S.layout)return;const snapshot=clone(S.layout),result=await validate(snapshot);adoptNormalized(snapshot,result.layout);message(`Layout passed server validation.${result.warnings?.length?'\n'+errorsText(result.warnings):' Native placement remains authoritative.'}`);});
  $('export-button').onclick=safely(async()=>{if(!S.layout)return;const exported=S.saveId?await api('/api/examples/'+encodeURIComponent(S.saveId)):S.layout;const blob=new Blob([JSON.stringify(exported,null,2)+'\n'],{type:'application/json'}),a=document.createElement('a'),url=URL.createObjectURL(blob);a.href=url;a.download=(S.layout.name || 'defense-layout').replace(/[^a-z0-9_-]+/gi,'-').slice(0,80)+'.json';a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);});
  $('import-button').onclick=()=>$('import-file').click();$('import-file').onchange=safely(async e=>{const file=e.target.files[0];e.target.value='';if(!file)return;if(file.size>2_000_000)throw Error('Choose a layout JSON smaller than 2 MB.');const layout=parseLayout(await file.text()),checked=await validate(layout);await loadCase(checked.layout.case_id,checked.layout);message(`Imported “${checked.layout.name || 'Untitled defense'}”. Ready to edit or test.${checked.warnings?.some(w=>String(w).includes('snapped'))?'\n'+errorsText(checked.warnings):''}`);});
  function value(n,d=1){return typeof n==='number'&&Number.isFinite(n)?fmt(n,d):'unknown';}
  function lossLabel(point){const b=point?.loss_bounds;return b&&Number.isFinite(b.lower)&&Number.isFinite(b.upper)&&b.lower!==b.upper?`${value(b.lower)}–${value(b.upper)} (sample bounds; upper used)` : value(point?.loss_resource_value);}
  function timeLabel(point){const bounds=point?.time_bounds;if(bounds&&Number.isFinite(bounds.lower)&&Number.isFinite(bounds.upper)&&bounds.lower!==bounds.upper)return `${fmt(bounds.lower,1)}–${fmt(bounds.upper,1)} s (sample bounds)`;return typeof point?.time_seconds==='number'?`${fmt(point.time_seconds,1)} s`:point?.status==='unknown'?`unknown: ${point.reason || 'insufficient evidence'}`:'not observed by horizon';}
  function textElement(tag,text,className=''){const e=document.createElement(tag);e.textContent=text;if(className)e.className=className;return e;}
  function assessmentCurrent(){return assessmentMethodSupported(S.job?.summary?.assessment) && S.evalFingerprint===layoutFingerprint(S.layout);}
  function pointButton(point,label){const b=textElement('button',label,'quiet');b.dataset.frontierWave=point.wave_index;b.onclick=safely(()=>loadReplay(point.wave_index));return b;}
  function renderFrontier(report){
    const goal=$('frontier-goal').value,points=frontierPoints(report,goal).map(p=>({...p,source:'Current'}));
    if(S.comparison?.compatible)points.push(...frontierPoints({method_id:report.method_id,goals:S.comparison.frontiers?.reference},goal).map(p=>({...p,source:'Saved'})));
    const coverage=report.coverage?.goals?.[goal];$('frontier-coverage').textContent=coverage?`Objective coverage: defended ${coverage.defended?.successes ?? 0} observed successes / ${coverage.defended?.unknown ?? 0} unknown; bare ${coverage.bare?.successes ?? 0} observed successes / ${coverage.bare?.unknown ?? 0} unknown. Trials without an observed success do not establish an exact threshold.`:'';const body=$('frontier-table').tBodies[0];body.replaceChildren();
    for(const p of points){const row=document.createElement('tr'),label=`${p.source} ${p.side==='bare'?'bare control':'defended'} · ${p.percent ?? '?'}% · ${p.approach_id || 'registered'}`,cell=document.createElement('td');cell.append(p.source==='Current'&&p.side==='defended'?pointButton(p,label):document.createTextNode(label));row.append(cell,textElement('td',value(p.committed_resource_value)),textElement('td',lossLabel(p)),textElement('td',value(p.final_loss_resource_value)),textElement('td',timeLabel(p)));body.append(row);}
    if(!points.length){const row=document.createElement('tr'),cell=textElement('td','No qualified observed success for this objective. Missing or unqualified trials remain unknown.');cell.colSpan=5;row.append(cell);body.append(row);}
    const container=$('frontier-chart');container.replaceChildren();
    if(!points.length)return;
    const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg');svg.setAttribute('viewBox','0 0 540 255');svg.setAttribute('role','group');svg.setAttribute('aria-label','Observed frontier: committed resources horizontally, losses by objective confirmation vertically. Current defended points open a sampled replay.');
    const maxX=Math.max(1,...points.map(p=>p.committed_resource_value))*1.12,maxY=Math.max(1,...points.map(p=>p.loss_resource_value))*1.12;
    function node(tag,attrs,text){const el=document.createElementNS(ns,tag);for(const [key,val]of Object.entries(attrs))el.setAttribute(key,val);if(text!==undefined)el.textContent=text;svg.append(el);return el;}
    node('path',{d:'M 65 15 V 205 H 520',fill:'none',stroke:'#60767b'});
    for(let i=0;i<=4;i++){const x=65+i*455/4,y=205-i*190/4;node('text',{x,y:223,'text-anchor':'middle'},fmt(maxX*i/4));node('text',{x:56,y:y+4,'text-anchor':'end'},fmt(maxY*i/4,maxY<5?1:0));}
    node('text',{x:290,y:248,'text-anchor':'middle'},'Force commitment · M + E/60');node('text',{x:13,y:115,transform:'rotate(-90 13 115)','text-anchor':'middle'},'Lost by confirmation · M + E/60');
    for(const p of points){const active=p.source==='Current'&&p.side==='defended',circle=node('circle',{cx:65+p.committed_resource_value/maxX*455,cy:205-p.loss_resource_value/maxY*190,r:p.source==='Saved'?10:p.side==='bare'?8:5,fill:p.source==='Saved'||p.side==='bare'?'none':'#9bd4b4',stroke:p.source==='Saved'?'#c0a4e4':p.side==='bare'?'#edc975':'#15232a','stroke-width':p.source==='Saved'||p.side==='bare'?2:1,'pointer-events':active?'auto':'none',...(active?{tabindex:'0',role:'button','aria-label':`Open ${p.percent}% ${p.approach_id} replay`}:{})});const title=document.createElementNS(ns,'title');title.textContent=`${p.source} ${p.side} · ${p.percent}% ${p.approach_id} · commit ${value(p.committed_resource_value)}, lost by confirmation ${lossLabel(p)}, final episode ${value(p.final_loss_resource_value)} · ${timeLabel(p)}`;circle.append(title);if(active){circle.onclick=safely(()=>loadReplay(p.wave_index));circle.onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();circle.onclick();}};}}
    container.append(svg,textElement('p','Mint dot: defended · Gold ring: bare control · Purple outline: saved reference','hint'));
  }
  function renderAssessment(){
    const report=S.job?.summary?.assessment,current=report && S.evalFingerprint===layoutFingerprint(S.layout),supported=assessmentMethodSupported(report);$('assessment-panel').hidden=!current;$('compare-button').disabled=!current || !supported || !$('comparison-select').value;
    if(!current)return;
    $('assessment-body').hidden=!supported;$('historical-assessment').hidden=supported;if(!supported)return;
    const c=report.coverage || {};$('assessment-coverage').textContent=`${c.total ?? 0} trials · ${c.defended_qualified ?? 0} defended qualified · ${c.bare_qualified ?? 0} bare qualified · ${c.paired_qualified ?? 0} paired qualified · ${c.unknown ?? 0} unknown · ${c.skipped ?? 0} skipped. Unknown evidence cannot support a frontier.`;
    $('assessment-investment').textContent=`Installed defense: ${value(report.defense_cost?.resource_value)} M + E/60 · ${value(report.defense_cost?.build_work)} build work (independent). Capital is not counted again as attacker loss.`;
    renderFrontier(report);
    const profiles=$('assessment-profiles');profiles.replaceChildren(textElement('h3','Explicit attacker-preference scenarios'),textElement('p','These are declared preference and loss-tolerance assumptions. They are not estimates of real opponent willingness or deterrence probability.','hint'));
    const metricLabels={loss_resource_value:'losses by objective confirmation',committed_resource_value:'force commitment',time_seconds:'objective time'};
    for(const profile of report.profiles || []){const card=textElement('article','','profile-card');card.append(textElement('h4',profile.label),textElement('p',`Attacker goal: ${{deny_25:'destroy 25% of production',destroy_extractors:'destroy all selected extractors',foothold:'sampled clearing-and-hold proxy'}[profile.goal] || profile.goal}. Prioritize ${(profile.assumptions?.priority || []).map(k=>metricLabels[k] || k).join(' → ')}. Loss tolerance: ${value(100*profile.assumptions?.max_loss_fraction,0)}% of commitment.`,'hint'));for(const side of ['defended','bare']){const result=profile[side] || {},selected=result.selected,coverage=result.coverage || {};card.append(textElement('p',`${side==='defended'?'Against your defense':'Without defenses'}: ${selected?'attacker has an observed raid meeting these assumptions':'no tested raid met these assumptions'}${selected?` · ${selected.approach_id || 'registered'} approach · ${selected.percent ?? '?'}% · committed ${value(selected.committed_resource_value)}, lost by objective confirmation ${lossLabel(selected)} M + E/60 (final episode ${value(selected.final_loss_resource_value)}) · ${timeLabel(selected)}`:''}`));if(selected&&side==='defended')card.append(pointButton(selected,'Play this raid'));card.append(textElement('small',`Coverage: ${coverage.total ?? c.total ?? 0} trials · ${coverage.successes ?? 0} successes · ${coverage.acceptable ?? 0} acceptable · ${coverage.unknown ?? 0} unknown`));}profiles.append(card);}
    const body=$('assessment-trials').tBodies[0];body.replaceChildren();
    for(const wave of S.job.waves || []){const pair=wave.assessment || {},m=pair.defended,p=m?.production,row=document.createElement('tr');row.append(textElement('td',`${wave.percent}% · ${wave.approach_id || 'registered'}`),textElement('td',`${value(m?.force?.committed?.resource_value ?? wave.actual_cost)} / ${value(m?.force?.lost?.resource_value)} / ${value(m?.force?.surviving_resource_value)} · approx ${value(m?.force?.mobilized_resource_seconds?.estimate)} resource·s mobilized`),textElement('td',`${value(typeof p?.final_lost_fraction==='number'?100*p.final_lost_fraction:null)}% of ${value(p?.initial_metal_per_second,2)} M/s`),textElement('td',`${value(p?.metal_generated)} / ${value(pair.incremental?.qualified?pair.incremental.metal_preserved:null)} M`),textElement('td',`${m?.goals?`25%: ${timeLabel(m.goals.deny_25)}; 50%: ${timeLabel(m.goals.deny_50)}; all: ${timeLabel(m.goals.destroy_extractors)}; foothold: ${timeLabel(m.goals.foothold)}. `:''}${value(m?.horizon_seconds)} s horizon · ${m?.qualified?`native qualified${p?.qualified===false?'; production unknown: '+(p.reasons || []).join('; '):''}`:`unknown: ${(m?.reasons || [wave.reason || pair.reason || wave.outcome || 'missing evidence']).join('; ')}`}`));body.append(row);}
    $('assessment-limitations').textContent=(report.limitations || []).join(' ');
  }
  $('frontier-goal').onchange=()=>{if(assessmentCurrent())renderFrontier(S.job.summary.assessment);};
  $('comparison-select').onchange=()=>{S.comparison=null;S.comparisonToken++;$('comparison-result').replaceChildren();if(assessmentCurrent())renderAssessment();};
  $('compare-button').onclick=async()=>{const token=++S.comparisonToken,id=S.job?.id,example=$('comparison-select').value;S.comparison=null;if(assessmentCurrent())renderFrontier(S.job.summary.assessment);$('compare-button').disabled=true;$('comparison-result').textContent='Comparing recorded contexts…';try{const comparison=await api('/api/compare',{job_id:id,example_id:example});if(token!==S.comparisonToken || S.job?.id!==id || !assessmentCurrent())return;S.comparison=comparison;const target=$('comparison-result');target.replaceChildren();if(!comparison.compatible){target.append(textElement('p',`Incompatible assessment context: ${(comparison.reasons || []).map(r=>typeof r==='string'?r:JSON.stringify(r)).join('; ')}`));}else{const c=comparison.coverage || {};target.append(textElement('p',`Matching attack signatures: ${c.matched ?? comparison.matched_attacks?.length ?? 0} · current only: ${c.current_only ?? 0} · saved only: ${c.reference_only ?? 0}. Differing force coverage cannot support an aggregate winner.`),textElement('p',`Defense investment: current ${value(comparison.defense_cost?.current?.resource_value)} vs saved ${value(comparison.defense_cost?.reference?.resource_value)} M + E/60; build work ${value(comparison.defense_cost?.current?.build_work)} vs ${value(comparison.defense_cost?.reference?.build_work)} (independent).`));const detail=textElement('details',''),summary=textElement('summary','Matched attack effects');detail.append(summary);for(const attack of comparison.matched_attacks || []){const effects=attack.effects || [];detail.append(textElement('p',`Matching signature: ${attack.current?.length || 0} current × ${attack.reference?.length || 0} saved observations. Each matching pair is retained.`));for(const effect of effects)detail.append(textElement('p',effect.qualified?`${effect.current_trial_id || 'Current trial'} vs ${effect.reference_trial_id || 'saved trial'} — current minus saved: attacker losses ${value(effect.attacker_loss_delta)} M + E/60; generated income ${value(effect.metal_generated_delta)} M; production lost ${value(typeof effect.production_lost_fraction_delta==='number'?100*effect.production_lost_fraction_delta:null)} percentage points. Objective time differences: ${Object.entries(effect.goal_time_deltas || {}).map(([goal,delta])=>goal+': '+value(delta)+' s').join('; ')}.`:'Matching pair is unqualified; effect remains unknown.'));if(!effects.length)detail.append(textElement('p','No qualified comparable effect available for this signature.'));}target.append(detail);const uniqueLimits=(comparison.limitations || []).filter(limit=>!(S.job.summary.assessment.limitations || []).includes(limit));if(uniqueLimits.length)target.append(textElement('p',uniqueLimits.join(' ')));}renderFrontier(S.job.summary.assessment);}catch(e){if(token===S.comparisonToken){S.comparison=null;$('comparison-result').textContent=`Comparison unavailable: ${e.message}`;if(assessmentCurrent())renderFrontier(S.job.summary.assessment);}}finally{if(token===S.comparisonToken)$('compare-button').disabled=!assessmentCurrent() || !$('comparison-select').value;}};
  function settings(){durationTicks($('duration-seconds').value);const max=Number($('max-percent').value),seed=Number($('seed-input').value),ticks=Number($('ticks-input').value);if(!Number.isInteger(max)||max<50||max>500||max%10)throw Error('Set the ceiling to 50–500% in 10-point steps.');if(!Number.isInteger(seed)||seed<0||seed>4294967295)throw Error('Seed must be an integer from 0 to 4,294,967,295.');if(!Number.isInteger(ticks)||ticks<30||ticks>18000)throw Error('Tick limit must be an integer from 30 to 18,000.');return {threat:$('threat-select').value,max_percent:max,seed,max_ticks:ticks,...(S.bootstrap.assessment_modes?.includes('outpost')?outpostSettings($('evaluation-mode').value,$('evaluation-mode').value==='outpost'?['registered','opposite','left','right'].filter(a=>$('approach-'+a).checked):['registered'],Number($('occupation-seconds').value),$('stop-on-break').checked):{stop_on_break:$('stop-on-break').checked})};}
  function settingsUnchanged(snapshot){try{return JSON.stringify(settings())===JSON.stringify(snapshot);}catch(_){return false;}}
  function applyEvaluationSettings(settings){for(const [id,key]of [['evaluation-mode','mode'],['max-percent','max_percent'],['seed-input','seed'],['ticks-input','max_ticks'],['occupation-seconds','occupation_seconds'],['threat-select','threat']])if(settings[key]!==undefined)$(id).value=settings[key];for(const approach of ['registered','opposite','left','right'])$('approach-'+approach).checked=(settings.approaches || ['registered']).includes(approach);$('duration-seconds').value=Number($('ticks-input').value)/30;$('stop-on-break').checked=settings.stop_on_break!==false;modeControls();renderTestPlan();}
  function renderTestPlan(){try{const p=testWorkload(settings()),seconds=Number($('ticks-input').value)/30;$('test-plan').textContent=`${p.levels} level${p.levels===1?'':'s'} × ${p.approaches} approach${p.approaches===1?'':'es'} = ${p.trials} paired trial${p.trials===1?'':'s'} · ${p.maximum?'up to ':''}${p.battles} battles (defended + bare control), ${fmt(seconds,3)} s each.${p.maximum?' Stops early after a qualified mission break.':''} Unaffordable or unstageable trials may be skipped.`;}catch(e){$('test-plan').textContent=e.message;}}
  function modeControls(){const outpost=$('evaluation-mode').value==='outpost';$('outpost-controls').hidden=!outpost;$('stop-on-break').disabled=outpost;$('stop-on-break').closest('label').hidden=outpost;$('challenge-title').textContent=outpost?'Measure the cost of aggression':'Find the breaking point';}
  for(const id of ['evaluation-mode','threat-select','max-percent','seed-input','ticks-input','stop-on-break','occupation-seconds','approach-registered','approach-opposite','approach-left','approach-right'])$(id).onchange=()=>{if(id==='ticks-input')$('duration-seconds').value=Number($('ticks-input').value)/30;modeControls();renderTestPlan();if(S.layout){markEdited();update();}};
  $('duration-seconds').onchange=safely(()=>{markEdited();renderTestPlan();const ticks=durationTicks($('duration-seconds').value);$('ticks-input').value=ticks;$('duration-seconds').value=ticks/30;update();});
  $('quick-test-button').onclick=()=>{const preset=quickTestSettings();$('max-percent').value=preset.max_percent;$('ticks-input').value=preset.max_ticks;$('duration-seconds').value=60;for(const approach of ['registered','opposite','left','right'])$('approach-'+approach).checked=preset.approaches.includes(approach);markEdited();update();message('Quick first test settings applied. Your layout is unchanged. Choose Test defense to run it.');};
  $('evaluate-button').onclick=safely(async()=>{const requestSettings=settings(),before=clone(S.layout);$('evaluate-button').disabled=true;try {const checked=await validate(before),snapshot=checked.layout;adoptNormalized(before,snapshot);const job=await api('/api/evaluate',{layout:snapshot,settings:requestSettings});adoptNormalized(snapshot,job.layout || snapshot);const fingerprint=layoutFingerprint(job.layout || snapshot);S.comparison=null;S.comparisonToken++;$('comparison-result').replaceChildren();S.job={...job,waves:[],fingerprint};S.evalFingerprint=layoutFingerprint(S.layout)===fingerprint&&settingsUnchanged(requestSettings)?fingerprint:null;S.replay=null;S.playing=false;renderJob();poll(job.id);if(checked.warnings?.some(w=>String(w).includes('snapped')))message(errorsText(checked.warnings));}finally{update();}});
  function renderJob(){const job=S.job;if(!job)return;const stale=S.evalFingerprint!==layoutFingerprint(S.layout),running=activeJob(),status=$('evaluation-status');status.className='evaluation-status'+(stale?' stale':running?'':' current');
    const progress=job.progress,total=job.settings?.max_percent?evaluationWaveTotal(job.settings):'?';let progressText=typeof progress==='string'?progress:progress && typeof progress==='object'?progress.message || `${progress.completed ?? progress.completed_waves ?? job.waves?.length ?? 0} / ${progress.total ?? progress.total_waves ?? total} waves${progress.current_percent!==null && progress.current_percent!==undefined?' · '+progress.current_percent+'%':''}${(progress.current_approach || progress.current_approach_id)?' · '+(progress.current_approach || progress.current_approach_id):''}`:'';
    status.textContent=stale?`Earlier layout · ${job.status}${progressText?' · '+progressText:''}`:`${{queued:'Queued',running:'Native evaluation running',complete:'Evaluation complete',cancelled:'Evaluation cancelled',failed:'Evaluation failed'}[job.status] || job.status}${progressText?' · '+progressText:''}`;
    if(job.status==='complete'){const broken=(job.waves || []).find(w=>w.outcome==='broken' && w.qualified);status.textContent+=job.settings?.mode==='outpost'?` · ${job.waves?.length || 0} / ${total} sampled trials`:broken?` · first qualified break ${broken.percent}%`:' · no qualified break in evaluated waves';}
    if(job.error)status.textContent+=' · '+(typeof job.error==='string'?job.error:JSON.stringify(job.error));$('cancel-button').hidden=!running;$('evaluate-button').disabled=running || !S.layout.defenders.length;$('job-progress').hidden=!running;
    if(typeof progress==='number')$('job-progress').value=progress<=1?progress*100:progress;else if(progress?.total || progress?.total_waves)$('job-progress').value=100*(progress.completed ?? progress.completed_waves ?? job.waves?.length ?? 0)/(progress.total ?? progress.total_waves);else $('job-progress').removeAttribute('value');
    $('waves').replaceChildren();for(const [n,wave] of (job.waves || []).entries()){const b=document.createElement('button');b.className='wave';b.dataset.wave=wave.index ?? n;b.title=wave.reason || 'Open sampled battle replay';const top=document.createElement('span');top.className='wave-top';const percent=document.createElement('strong');percent.textContent=`${wave.percent}%${wave.approach_id?' · '+wave.approach_id:''}`;const outcome=document.createElement('span');outcome.className=wave.outcome;outcome.textContent=`${wave.outcome}${wave.qualified?' · qualified':''}`;top.append(percent,outcome);const cost=document.createElement('small');cost.textContent=`Target ${fmt(wave.target_cost,1)} · actual ${fmt(wave.actual_cost,1)} value`;const detail=document.createElement('small');detail.textContent=wave.reason || (wave.attackers || []).map(a=>`${a.count} × ${a.definition}`).join(', ');b.append(top,cost,detail);if(wave.assessment?.defended){const m=wave.assessment.defended,extra=document.createElement('small');extra.textContent=`Committed ${value(m.force?.committed?.resource_value)} · final losses ${value(m.force?.lost?.resource_value)} · final survivors ${value(m.force?.surviving_resource_value)} M + E/60`;b.append(extra);}b.disabled=['unaffordable','unstageable'].includes(wave.outcome) || (job.settings?.mode==='outpost'&&(!wave.request_file || !wave.result_file));b.onclick=safely(()=>loadReplay(wave.index ?? n));$('waves').append(b);}
    renderAssessment();
  }
  async function poll(id){clearTimeout(S.pollTimer);try{const job=await api('/api/jobs/'+encodeURIComponent(id));if(S.job?.id!==id)return;S.job={...S.job,...job};renderJob();if(activeJob())S.pollTimer=setTimeout(()=>poll(id),900);else update();}catch(e){message(`Evaluation status unavailable: ${e.message} Retrying in 3 seconds.`,true);if(S.job?.id===id)S.pollTimer=setTimeout(()=>poll(id),3000);}}
  $('cancel-button').onclick=safely(async()=>{if(!S.job)return;const id=S.job.id;const r=await api('/api/jobs/'+encodeURIComponent(id)+'/cancel',{});S.job={...S.job,...r};renderJob();poll(id);});
  async function loadReplay(index){const token=++S.replayToken,id=S.job.id,assessment=clone(S.job.summary?.assessment || null),mode=S.job.settings?.mode || 'survival';$('replay-title').textContent='Loading sampled replay…';const replay=await api('/api/jobs/'+encodeURIComponent(id)+'/replay?wave='+encodeURIComponent(index));if(token!==S.replayToken || S.job?.id!==id)return;if(replay.map_id!==S.case.map_id){$('replay-title').textContent='Replay belongs to another battlefield';throw Error('Choose the original battlefield to view this earlier test, or test the current layout.');}if(!replay.result?.frames?.length){$('replay-title').textContent='No sampled replay for this wave';throw Error('This wave has no sampled frames. Its recorded outcome is still shown in the wave list.');}S.replay={...replay,assessment,mode};S.frame=0;S.playing=false;$('replay-slider').max=replay.result.frames.length-1;$('replay-slider').value=0;$('replay-slider').disabled=false;$('play-button').disabled=false;$('play-button').textContent='▶ Play';$('exit-replay').hidden=false;const wave=(S.job.waves || []).find(w=>(w.index ?? S.job.waves.indexOf(w))===index);$('replay-title').textContent=`${wave?.percent ?? '?'}% ${wave?.approach_id || ''} wave · ${wave?.outcome || 'recorded fight'}${S.evalFingerprint!==layoutFingerprint(S.layout)?' · earlier layout':''}`;$('replay-detail').textContent=`${replay.result.frames.length} sampled frames · all units visible · ${fmt(replay.result.defense_shots ?? replay.result.defense_shots_lower_bound)} defense shots${replay.result.fitness_qualified===false?' · outcome not qualified':''}`;$('waves').querySelectorAll('button').forEach(b=>b.classList.toggle('active',Number(b.dataset.wave)===index));updateFrame();update();}
  function updateFrame(){const f=S.replay?.result.frames?.[S.frame];$('replay-slider').value=S.frame;$('replay-tick').textContent=f?`${fmt(f.tick/30,1)} s · tick ${f.tick}`:'—';draw();}
  $('play-button').onclick=()=>{if(!S.replay)return;if(S.frame>=S.replay.result.frames.length-1)S.frame=0;S.playing=!S.playing;$('play-button').textContent=S.playing?'Ⅱ Pause':'▶ Play';updateFrame();};$('replay-slider').oninput=e=>{S.frame=Number(e.target.value);S.playing=false;$('play-button').textContent='▶ Play';updateFrame();};$('exit-replay').onclick=()=>{S.replay=null;S.playing=false;$('exit-replay').hidden=true;$('play-button').textContent='▶ Play';update();};
  let animationTime=0;function animate(t){if(S.playing && S.replay && t-animationTime>125){animationTime=t;if(S.frame<S.replay.result.frames.length-1){S.frame++;updateFrame();}else{S.playing=false;$('play-button').textContent='▶ Play';}}requestAnimationFrame(animate);}requestAnimationFrame(animate);
  $('case-select').onchange=safely(e=>loadCase(e.target.value));$('faction-select').onchange=()=>{if(!S.layout)return;edit(()=>{S.layout.faction=$('faction-select').value;S.layout.defenders=[];S.selected=-1;S.tool=null;});palette();message('Faction changed. Start a fresh layout with faction-correct defenses. Undo restores the previous design.');};
  $('layout-name').oninput=()=>{if(S.layout){S.layout.name=$('layout-name').value;markEdited();}};$('layout-notes').oninput=()=>{if(S.layout){S.layout.notes=$('layout-notes').value;markEdited();}};
  $('select-tool').onclick=()=>setTool(null);$('rotate-button').onclick=rotate;$('delete-button').onclick=remove;$('undo-button').onclick=()=>{const faction=S.layout?.faction;undo();if(S.layout && S.layout.faction!==faction){$('faction-select').value=S.layout.faction;palette();}};$('fit-button').onclick=fit;$('focus-button').onclick=focusTarget;$('zoom-in').onclick=()=>zoom(1.3);$('zoom-out').onclick=()=>zoom(1/1.3);$('show-ranges').onchange=draw;$('show-mask').onchange=draw;$('refresh-library').onclick=safely(refreshLibrary);$('help-button').onclick=()=>{$('help').hidden=!$('help').hidden;$('help-button').setAttribute('aria-expanded',String(!$('help').hidden));};
  document.addEventListener('keydown',e=>{if(['INPUT','TEXTAREA','SELECT'].includes(document.activeElement?.tagName))return;if(e.key==='Escape'){setTool(null);S.drag=null;}if(e.key.toLowerCase()==='r'){e.preventDefault();rotate();}if(e.key==='Delete' || e.key==='Backspace'){e.preventDefault();remove();}if((e.ctrlKey || e.metaKey)&&e.key.toLowerCase()==='z'){e.preventDefault();$('undo-button').click();}if(e.key==='?')$('help-button').click();});
  new ResizeObserver(sizeCanvas).observe($('canvas-wrap'));
  safely(async()=>{S.bootstrap=await api('/api/bootstrap');if(S.bootstrap.guide_url==='/guide'){$('guide-link').hidden=false;}const supported=S.bootstrap.assessment_modes?.includes('outpost');const option=$('evaluation-mode').querySelector('[value=outpost]');option.disabled=!supported;if(!supported)option.textContent='Outpost · restart workshop to enable';$('evaluation-mode').value=S.bootstrap.defaults?.mode || 'survival';if(S.bootstrap.defaults?.occupation_seconds)$('occupation-seconds').value=S.bootstrap.defaults.occupation_seconds;modeControls();S.units=S.bootstrap.units || [];S.catalog=new Map(S.units.map(u=>[u.id,u]));if(!S.bootstrap.cases?.length)throw Error('The workshop bundle has no scenarios. Prepare the source bundle and restart the server.');$('case-select').replaceChildren();for(const c of S.bootstrap.cases){const o=document.createElement('option');o.value=c.id;o.textContent=c.title;$('case-select').append(o);}$('case-select').disabled=false;for(const [id,key] of [['max-percent','max_percent'],['seed-input','seed'],['ticks-input','max_ticks']])if(S.bootstrap.defaults?.[key]!==undefined)$(id).value=S.bootstrap.defaults[key];$('duration-seconds').value=Number($('ticks-input').value)/30;renderTestPlan();renderLibrary(S.bootstrap.examples || []);await loadCase(S.bootstrap.cases[0].id);message('Choose a defense in the palette, then click the map to place it.');}) ();
})();
