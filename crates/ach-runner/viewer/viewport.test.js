"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const V = require("./viewport.js");
const map={x:4096,z:2048}, frame={width:1000,height:600};
const close=(a,b)=>assert.ok(Math.abs(a-b)<1e-8,`${a} != ${b}`);

test("fit projects the whole map and screen/world coordinates round trip",()=>{
  const camera=V.fit(map),p=V.project(map,frame,camera);
  close(p.x({x:2048}),500);close(p.z({z:1024}),300);
  assert.ok(p.x({x:0})>=43 && p.x({x:4096})<=957);
  const a={x:735,z:1620},b=p.world(p.x(a),p.z(a));close(a.x,b.x);close(a.z,b.z);
});
test("wheel zoom preserves the world point under the pointer",()=>{
  const camera=V.fit(map),pointer={x:700,y:230},before=V.project(map,frame,camera).world(pointer.x,pointer.y);
  const zoomed=V.zoomAt(map,frame,camera,pointer,-120),after=V.project(map,frame,zoomed).world(pointer.x,pointer.y);
  assert.ok(zoomed.zoom>1);close(before.x,after.x);close(before.z,after.z);
  const back=V.zoomAt(map,frame,zoomed,pointer,120);close(back.zoom,1);close(back.x,camera.x);close(back.z,camera.z);
});
test("pan moves the map by CSS pixels at any zoom and stays bounded",()=>{
  const camera=V.zoomAt(map,frame,V.fit(map),{x:500,y:300},-400),a=V.project(map,frame,camera);
  const next=V.panBy(map,frame,camera,80,-25),b=V.project(map,frame,next);
  close(b.x({x:2000})-a.x({x:2000}),80);close(b.z({z:1000})-a.z({z:1000}),-25);
  const edge=V.panBy(map,frame,next,1e9,-1e9);assert.equal(edge.x,0);assert.equal(edge.z,map.z);
  assert.notDeepEqual(V.panBy(map,frame,V.fit(map),10,10),V.fit(map));
});
test("zoom is finite and capped, resize preserves camera center, fit resets",()=>{
  const camera=V.zoomAt(map,frame,V.fit(map),{x:500,y:300},-1e9);assert.equal(camera.zoom,32);
  const smaller=V.project(map,{width:400,height:300},camera);close(smaller.x(camera),200);close(smaller.z(camera),150);
  assert.equal(V.zoomAt(map,frame,camera,{x:500,y:300},1e9).zoom,1);
  assert.deepEqual(V.fit(map),{zoom:1,x:2048,z:1024});
  assert.throws(()=>V.fit({x:NaN,z:2048}));assert.throws(()=>V.project(map,{width:0,height:600},camera));
});
test("wheel delta units normalize across mice, touchpads and page devices",()=>{
  assert.equal(V.wheelPixels(3,1,600),48);assert.equal(V.wheelPixels(1,2,600),600);assert.equal(V.wheelPixels(5,0,600),5);
});
test("terrain raster budget is independent of zoom and stays bounded on large maps",()=>{
  assert.deepEqual(V.rasterSize(map,65,33),{width:1024,height:512});
  const huge=V.rasterSize({x:65536,z:65536},8193,8193);
  assert.deepEqual(huge,{width:2048,height:2048});
});

function fixture(){
  const listeners=new Map(),captured=[],released=[],windowListeners=new Map();let camera=V.fit(map),draws=0,dragging=false;
  const win={addEventListener:(name,fn)=>windowListeners.set(name,fn),removeEventListener:name=>windowListeners.delete(name)};
  const canvas={ownerDocument:{defaultView:win},getBoundingClientRect:()=>({left:50,top:80,...frame}),
    addEventListener:(name,fn,options)=>listeners.set(name,{fn,options}),removeEventListener:name=>listeners.delete(name),
    setPointerCapture:id=>captured.push(id),releasePointerCapture:id=>released.push(id),hasPointerCapture:id=>captured.includes(id)&&!released.includes(id)};
  const binding=V.bind(canvas,{getView:()=>({map,camera}),update:c=>{camera=c;draws++;},onDrag:active=>{dragging=active;}});
  const emit=(name,props={})=>{const e={button:0,buttons:0,pointerId:7,clientX:550,clientY:380,preventDefault(){this.prevented=true;},...props};listeners.get(name)?.fn(e);return e;};
  return{listeners,captured,released,windowListeners,binding,emit,get camera(){return camera;},get draws(){return draws;},get dragging(){return dragging;}};
}
test("wheel consumes map scrolling and uses local CSS coordinates",()=>{
  const f=fixture(),e=f.emit("wheel",{deltaY:-120,deltaMode:0});assert.ok(e.prevented);assert.equal(f.listeners.get("wheel").options.passive,false);
  assert.ok(f.camera.zoom>1);close(f.camera.x,2048);close(f.camera.z,1024);assert.equal(f.draws,1);
});
test("only middle drag captures, moves, releases and cancels without stale motion",()=>{
  const f=fixture();f.emit("pointerdown",{button:0});assert.equal(f.dragging,false);
  assert.ok(f.emit("pointerdown",{button:1,buttons:4}).prevented);assert.equal(f.dragging,true);assert.deepEqual(f.captured,[7]);
  f.emit("pointermove",{buttons:4,clientX:590});assert.ok(f.camera.x<2048);const moved={...f.camera};
  f.emit("pointerup",{button:1});assert.equal(f.dragging,false);assert.deepEqual(f.released,[7]);
  f.emit("pointermove",{buttons:4,clientX:630});assert.deepEqual(f.camera,moved);
  f.emit("pointerdown",{button:1,buttons:4});f.emit("pointercancel");assert.equal(f.dragging,false);
});
test("lost capture, released buttons, blur and disposal always end middle drag",()=>{
  for(const ending of ["lostpointercapture","buttons","blur","dispose"]){
    const f=fixture();f.emit("pointerdown",{button:1,buttons:4});
    if(ending==="buttons")f.emit("pointermove",{buttons:0});else if(ending==="blur")f.windowListeners.get("blur")();else if(ending==="dispose")f.binding.dispose();else f.emit(ending);
    assert.equal(f.dragging,false,ending);if(ending==="dispose")assert.equal(f.listeners.size,0);
  }
});
