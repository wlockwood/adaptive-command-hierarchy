/* Pure camera math and scoped pointer controls, shared by offline replays. */
(function(root){
  "use strict";
  const PADDING=43, MIN_ZOOM=1, MAX_ZOOM=32;
  const finite=Number.isFinite, clamp=(v,lo,hi)=>Math.max(lo,Math.min(hi,v));
  function checkMap(map){
    if(!map||!finite(map.x)||!finite(map.z)||map.x<=0||map.z<=0)throw Error("Invalid map dimensions");
  }
  function fit(map){checkMap(map);return{zoom:1,x:map.x/2,z:map.z/2};}
  function normalize(map,camera){
    checkMap(map);
    if(!camera||![camera.zoom,camera.x,camera.z].every(finite))throw Error("Invalid camera");
    return{zoom:clamp(camera.zoom,MIN_ZOOM,MAX_ZOOM),x:clamp(camera.x,0,map.x),z:clamp(camera.z,0,map.z)};
  }
  function project(map,frame,camera){
    const c=normalize(map,camera);
    if(!frame||!finite(frame.width)||!finite(frame.height)||frame.width<=0||frame.height<=0)throw Error("Invalid viewport size");
    const scale=Math.min(Math.max(1,frame.width-2*PADDING)/map.x,Math.max(1,frame.height-2*PADDING)/map.z)*c.zoom;
    const offsetX=frame.width/2-c.x*scale,offsetZ=frame.height/2-c.z*scale;
    return{scale,offsetX,offsetZ,x:p=>offsetX+p.x*scale,z:p=>offsetZ+p.z*scale,
      world:(x,y)=>({x:(x-offsetX)/scale,z:(y-offsetZ)/scale}),
      left:Math.max(0,offsetX-10),right:Math.min(frame.width,offsetX+map.x*scale+10)};
  }
  function zoomAt(map,frame,camera,pointer,deltaPixels){
    const c=normalize(map,camera);
    if(!pointer||!finite(pointer.x)||!finite(pointer.y)||!finite(deltaPixels))return c;
    const zoom=clamp(c.zoom*Math.exp(clamp(-deltaPixels*0.0015,-20,20)),MIN_ZOOM,MAX_ZOOM);
    if(zoom===c.zoom)return c;
    const world=project(map,frame,c).world(pointer.x,pointer.y),nextScale=project(map,frame,{...c,zoom}).scale;
    return normalize(map,{zoom,x:world.x-(pointer.x-frame.width/2)/nextScale,z:world.z-(pointer.y-frame.height/2)/nextScale});
  }
  function panBy(map,frame,camera,dx,dy){
    const c=normalize(map,camera),scale=project(map,frame,c).scale;
    if(!finite(dx)||!finite(dy))return c;
    return normalize(map,{...c,x:c.x-dx/scale,z:c.z-dy/scale});
  }
  function wheelPixels(delta,mode,height){return delta*(mode===1?16:mode===2?height:1);}
  function rasterSize(map,cols,rows){
    checkMap(map);
    const size=clamp(Math.max(1024,(cols||1)*4,(rows||1)*4),1024,2048),edge=Math.max(map.x,map.z);
    return{width:Math.max(1,Math.round(size*map.x/edge)),height:Math.max(1,Math.round(size*map.z/edge))};
  }
  function bind(canvas,{getView,update,onDrag=()=>{}}){
    let drag=null;
    const listeners=[],win=canvas.ownerDocument?.defaultView;
    function end(){
      if(!drag)return;
      const id=drag.id;drag=null;onDrag(false);
      try{if(!canvas.hasPointerCapture||canvas.hasPointerCapture(id))canvas.releasePointerCapture?.(id);}catch{}
    }
    function listen(name,fn,options){canvas.addEventListener(name,fn,options);listeners.push([name,fn,options]);}
    listen("wheel",e=>{
      if(!finite(e.deltaY)||e.deltaY===0)return;
      e.preventDefault();const rect=canvas.getBoundingClientRect(),{map,camera}=getView();
      update(zoomAt(map,rect,camera,{x:e.clientX-rect.left,y:e.clientY-rect.top},wheelPixels(e.deltaY,e.deltaMode,rect.height)));
    },{passive:false});
    listen("pointerdown",e=>{
      if(e.button!==1||drag)return;
      e.preventDefault();drag={id:e.pointerId,x:e.clientX,y:e.clientY};
      try{canvas.setPointerCapture?.(e.pointerId);}catch{}
      onDrag(true);
    });
    listen("pointermove",e=>{
      if(!drag||e.pointerId!==drag.id)return;
      if(!(e.buttons&4)){end();return;}
      e.preventDefault();const {map,camera}=getView(),rect=canvas.getBoundingClientRect();
      update(panBy(map,rect,camera,e.clientX-drag.x,e.clientY-drag.y));drag.x=e.clientX;drag.y=e.clientY;
    });
    listen("pointerup",e=>{if(drag&&e.pointerId===drag.id&&(e.button===1||!(e.buttons&4)))end();});
    for(const event of ["pointercancel","lostpointercapture"])listen(event,e=>{if(drag&&e.pointerId===drag.id)end();});
    listen("auxclick",e=>{if(e.button===1)e.preventDefault();});
    win?.addEventListener("blur",end);
    return{dispose(){end();for(const [name,fn,options]of listeners)canvas.removeEventListener(name,fn,options);win?.removeEventListener("blur",end);}};
  }
  const api={fit,project,zoomAt,panBy,wheelPixels,rasterSize,bind};
  root.ACHViewport=api;if(typeof module!=="undefined"&&module.exports)module.exports=api;
})(globalThis);
