import {createPointer} from "./wheel-pointer.mjs"

const bus=new BroadcastChannel("mxb.desktop.v1")
const $=id=>document.getElementById(id)
const pointTo=createPointer($("pointer"))
let current=null,expiry,cached,aimSession,aimSlot=0,aimAngle=0
const slots=[]
function input(code,confirm=false){
  if(current&&(!current.pending||code===9))bus.postMessage({kind:"wheel-input",session:current.session,page:current.page,code,confirm})
}
function point(index,r,offset=0){
  const angle=(index*45+offset-90)*Math.PI/180
  return [240+r*Math.cos(angle),240+r*Math.sin(angle)]
}
function create(index){
  const path=document.createElementNS("http://www.w3.org/2000/svg","path")
  const p=(r,offset)=>point(index,r,offset).join(" ")
  path.setAttribute("d","M"+p(237,-22.5)+" A237 237 0 0 1 "+p(237,22.5)+" L"+p(94,22.5)+" A94 94 0 0 0 "+p(94,-22.5)+" Z")
  $("wedges").append(path)
  const el=document.createElement("button")
  el.className="slot"
  const [x,y]=point(index,166)
  Object.assign(el.style,{left:x/4.8+"%",top:y/4.8+"%"})
  const key=document.createElement("kbd"),label=document.createElement("span")
  el.append(key,label);$("slots").append(el)
  for(const area of [el,path]){
    area.onpointerenter=()=>{if(!current?.hold)highlight(index)}
    area.onpointerleave=()=>{if(!current?.hold)highlight(-1)}
    area.onclick=()=>{if(!current?.hold&&!el.disabled)input(index+1)}
  }
  return {el,path,key,label}
}
function highlight(index){
  const aimed=!!slots[index]
  slots.forEach(({el,path},i)=>{
    const active=index===i
    path.classList.toggle("active",active);el.classList.toggle("active",active)
  })
  pointTo(current?.hold&&aimed?aimAngle:null)
  const name=current?.empty||current?.slots[index]?.name||(aimed?"空位":"")
  if($("name").textContent!==name)$("name").textContent=name
  $("name").hidden=!name
}
for(let i=0;i<8;i++)slots.push(create(i))
function paint(state){
  if(current?.session!==state?.session)pointTo(null)
  current=state
  const hidden=!state
  if(document.body.hidden!==hidden)document.body.hidden=hidden
  clearTimeout(expiry)
  if(!state)return
  document.body.classList.toggle("hold",!!state.hold)
  expiry=setTimeout(()=>{pointTo(null);document.body.hidden=true;input(9)},15500)
  const {slots:items,buttons,count,page,preview,broadcast}=state
  $("route").textContent=preview?"预览 · 静音":broadcast?"播入频道":"仅本地"
  $("route").classList.toggle("warn",!preview&&broadcast)
  $("page").textContent=(page+1)+" / "+count
  $("prev").disabled=$("next").disabled=count<2
  slots.forEach(({el,path,key,label},i)=>{
    const item=items[i]
    el.disabled=!item
    key.textContent=item&&(buttons&(1<<(i+1)))?String(i+1):""
    label.textContent=item?.name||""
    path.classList.toggle("empty",!item)
    el.setAttribute("aria-label",item?String(i+1)+" "+item.name:"空位")
  })
  if(state.hold)return highlight(aimSession===state.session?aimSlot-1:-1)
  highlight(slots.findIndex(({el,path})=>el.matches(":hover")||path.matches(":hover")))
}
$("prev").onclick=()=>input(10)
$("next").onclick=()=>input(11)
window.addEventListener("mousedown",e=>{
  if(!current?.hold)return
  if(e.button===0||e.button===2)e.preventDefault()
  if(e.button===2)input(9)
  if(e.button===0)input(aimSession===current.session?aimSlot:0,true)
})
window.addEventListener("contextmenu",e=>{e.preventDefault();input(9)})
// A registered native listener can be silent for a physical device. Always
// forward real WebView scrolls; the shell pairs them with native ticks.
window.addEventListener("wheel",e=>{
  const delta=e.deltaY||e.deltaX
  if(!current||!delta)return
  e.preventDefault()
  input(delta<0?12:13)
},{passive:false,capture:true})
bus.onmessage=({data})=>{
  if(data.kind==="wheel-cache")cached=data.state
  if(data.kind==="wheel"&&(data.state||current?.session===data.session))paint(data.state)
}
const {listen}=window.__TAURI__.event
await listen("wheel-show",({payload:[session,buttons,raw,trigger]})=>{
  if(cached&&current?.session!==session)paint({...cached,session,buttons,raw,hold:trigger!=null,pending:true})
})
await listen("wheel-aim",({payload:[session,slot,angle]})=>{
  const sameSlot=aimSession===session&&aimSlot===slot
  aimSession=session;aimSlot=slot;aimAngle=angle
  if(!current?.hold||current.session!==session)return
  if(sameSlot&&slot)pointTo(angle)
  else highlight(slot-1)
})
await listen("wheel-closed",({payload})=>{if(current?.session===payload)paint(null)})
bus.postMessage({ready:"wheel"})
