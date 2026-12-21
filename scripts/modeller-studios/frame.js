import { createKozijn as seedFrame, updateCellType as seedCell, currentKozijn as activeFrame, selectKozijn as selectFrame } from './stores/kozijn.js';
import { openProjectJson as readFrames, isDirty as framesDirty } from './stores/project.js';
import { invoke as kernel, getWebRuntimeMode as frameRuntime } from './lib/tauri.js';
import { allProfiles as frameProfiles } from './stores/profiles.js';
import { buildFrameGroup as buildAssembly } from './components/viewer3d/frameGroup.js';
import { contourPoints as studioContour, clipToRect as studioClip } from './components/viewer3d/curvedMesh.js';

// For outlines without a machined 3D profile use the same contours as
// the elevation. Keep the infills and bars clipped to the inner contour.
function profileFrame(THREE,frame,g) {
  const {outerWidth:w,outerHeight:h,frameWidth:fw,frameDepth:depth,shape}=frame.frame;
  const kind=shape?.shapeType;
  let outer=g.trapezoidOuter, inner=g.trapezoidInner;
  if (kind==='elliptical') {
    const rx=shape.ellipseRx??w/2, ry=shape.ellipseRy??h/3;
    if(Math.min(rx,ry)<=fw) throw Error('Ellipse is too small for this profile.');
    const ring=d=>Array.from({length:96},(_,i)=>{
      const t=i*Math.PI/48;
      return [w/2+(rx-d)*Math.cos(t),h/2+(ry-d)*Math.sin(t)];
    });
    outer=ring(0);inner=ring(fw);
  }
  if(g.curvedFrame || !outer?.length || !inner?.length) {
    return {group:buildAssembly(THREE,frame,g,get(frameProfiles)),
      outline:g.curvedFrame ? studioContour(g.curvedFrame.outer) : []};
  }
  const group=new THREE.Group();
  function add(points,hole,thickness,glass=false) {
    if(points.length<3) return;
    const ring=arr=>arr.map(([x,y])=>new THREE.Vector2(x,-y));
    const profile=new THREE.Shape(ring(points));
    if(hole) profile.holes.push(new THREE.Path(ring(hole)));
    const geo=new THREE.ExtrudeGeometry(profile,{depth:thickness,bevelEnabled:false});
    const mesh=new THREE.Mesh(geo);
    mesh.userData.role=glass?'glass':'profile';
    mesh.position.z=-thickness/2;
    group.add(mesh);
  }
  add(outer,inner,depth);
  for(const rect of [...(g.hDividers??[]),...(g.vDividers??[])])
    add(studioClip(inner,rect),null,depth);
  const cells=g.cellRects??[];
  if(!cells.length) add(inner,null,24,true);
  for(const {rect,cellIndex} of cells) {
    const cell=frame.cells?.[cellIndex];
    const glass=!cell?.panelFilling;
    add(cells.length===1 ? inner : studioClip(inner,rect),null,
        glass ? cell?.glazing?.thicknessMm??24 : depth/2,glass);
  }
  return {group,outline:outer};
}
async function currentDesign() {
  const id = get(activeFrame)?.id;
  if (!id || frameRuntime() !== 'wasm') throw Error('Select a frame in the working project first.');
  const project = JSON.parse(await kernel('save_project',{}));
  const geometry = await kernel('get_kozijn_geometry',{id});
  const frame = project.kozijnen.find(k=>k.id===id);
  const THREE = await import('three');
  const {group,outline}=profileFrame(THREE,frame,geometry);
  group.updateMatrixWorld(true);
  const parts = [];
  const {outerWidth, outerHeight} = frame.frame;
  const point = new THREE.Vector3();
  group.traverseVisible(mesh=>{
    if (!mesh.isMesh) return;
    if (mesh.userData.role==='wall') {
      mesh.geometry.dispose();
      mesh.material.dispose();
      return;
    }
    const g=mesh.geometry, pos=g.getAttribute('position');
    const part=studioPart(mesh.userData.role==='glass' || mesh.material?.transmission>0);
    const vertex=i=>{
      point.fromBufferAttribute(pos,g.index?g.index.getX(i):i).applyMatrix4(mesh.matrixWorld);
      return [(point.x-outerWidth/2)/1000,-point.z/1000,(point.y+outerHeight)/1000];
    };
    for(let i=0,n=g.index?.count??pos.count;i+2<n;i+=3)
      part.add(vertex(i),vertex(i+1),vertex(i+2));
    part.finish(parts);
    g.dispose();
    for (const mat of [mesh.material].flat()) mat?.dispose();
  });
  const door = frame.cells?.some(cell=>['door','deur'].includes(cell.panelType));
  return {project, selected:id, parts, door,
    outline:outline.map(([x,y])=>[(x-outerWidth/2)/1000,(outerHeight-y)/1000])};
}
async function loadDesign(data) {
  if (get(framesDirty)) throw Error('Save the current frame design first.');
  if (data.seed) {
    const {name,width,height,door}=data.seed;
    await seedFrame(name,'K01',width,height);
    if(door) await seedCell(0,'door',null);
    return;
  }
  await readFrames(JSON.stringify(data.project),null);
  await selectFrame(data.selected);
}
