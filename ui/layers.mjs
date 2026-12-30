import {lines} from "./model.mjs"
const kind=document.body.id
const bus=new BroadcastChannel("mxb.desktop.v1")
let last=0,track,clock,options,demo=false
const $=id=>document.getElementById(id)
function paint() {
  if (!options) return
  const [line,sub]=demo?["在魔仙堡，听见彼此","桌面歌词 · 双行预览"]:lines(track,clock,Date.now(),options)
  if ($("line").textContent!==line) $("line").textContent=line
  if ($("sub").textContent!==sub) $("sub").textContent=sub
}
function drawRoster(data) {
  document.body.hidden=!data.frame
  document.body.classList.toggle("right",data.right)
  document.body.replaceChildren()
  if(!data.frame) return
  for(const m of data.frame.members) {
    const row=document.createElement("div")
    row.className=m.speaking?"member talking":"member"
    const icon=document.createElement("b"),name=document.createElement("span")
    icon.textContent=Array.from(m.name)[0]||"·"
    name.textContent=m.name
    row.append(icon,name)
    if(m.muted || m.speaking) {
      const tag=document.createElement("i")
      tag.textContent=m.muted?"闭麦":"发言中"
      row.append(tag)
    }
    document.body.append(row)
  }
  if(data.frame.extra) {
    const more=document.createElement("span")
    more.className="more"
    more.textContent="+"+data.frame.extra+" 人"
    document.body.append(more)
  }
}
bus.onmessage=({data})=>{
  if(data?.kind!==kind) return
  last=Date.now()
  if(kind==="voice") return drawRoster(data)
  options=data.options
  document.body.hidden=!options
  if(!options) {track=clock=null;return}
  if("track" in data) track=data.track
  clock=data.clock
  demo=data.demo
  document.body.style.setProperty("--size",data.size+"px")
  document.body.classList.toggle("locked",options.locked)
  document.querySelector('[data-action="dual"]').setAttribute("aria-pressed",String(options.dual))
  document.querySelector('[data-action="translate"]').setAttribute("aria-pressed",String(options.bilingual))
  paint()
}
if(kind==="lyrics") {
  for(const btn of document.querySelectorAll("button")) btn.onclick=()=>bus.postMessage({action:btn.dataset.action})
  $("drag").onmousedown=e=>{
    if(e.button===0 && !options?.locked) window.__TAURI__.window.getCurrentWindow().startDragging()
  }
  setInterval(()=>{if(!document.body.hidden)paint()},100)
}
setInterval(()=>{if(Date.now()-last>15000) document.body.hidden=true},2000)
bus.postMessage({ready:kind})
