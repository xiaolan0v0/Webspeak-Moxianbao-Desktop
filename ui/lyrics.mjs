import {lines} from "./model.mjs"
import {createLyricsToolbar,words,css} from "./toolbar.mjs"
const bus=new BroadcastChannel("mxb.desktop.v1")
const host=document.getElementById("toolbar"),main=document.querySelector("main")
const drag=document.getElementById("lines"),primary=document.getElementById("line"),sub=document.getElementById("translation")
let opts,track,clock,toolbar,demo=false,previous="",visible=false,hint=0,size=36,last=0,cleared=0,blur=0
const send=data=>bus.postMessage({kind:"lyric-ui",...data})
function fit(el,px){
  el.style.fontSize=px+"px"
  if(el.scrollWidth>el.clientWidth)el.style.fontSize=Math.max(14,Math.floor(px*el.clientWidth/el.scrollWidth))+"px"
}
function paint(){
  const now=Date.now()
  const adjusting=opts&&!opts.locked&&(host.hasAttribute("data-open")||main.matches(":hover"))
  let [top,bottom]=!opts||now-last>15000?["",""]:demo?["在魔仙堡，听见彼此","桌面歌词 · 双行预览"]:lines(track,clock,now,opts)
  if(!top&&opts&&now-last<=15000&&(now<hint||visible&&adjusting))top=words.idle
  if(visible!==!!top){
    visible=!!top;document.body.hidden=!visible;send({visible})
  }
  const key=JSON.stringify([top,bottom])
  if(previous===key)return
  previous=key;primary.textContent=top;sub.textContent=bottom
  if(top){fit(primary,size);if(bottom)fit(sub,Math.round(size*.7))}
}
function style(s){
  size=s.size;drag.dataset.font=s.font
  drag.classList.toggle("outline-text",s.stroke)
  drag.style.color=s.color;drag.style.opacity=String(s.opacity/100)
  drag.style.textShadow=s.shadow?"0 2px 5px rgb(0 0 0 / "+s.shadow+"%)":"none"
  main.style.setProperty("--lyric-tint",String(s.blur*.13))
  if(blur!==s.blur){blur=s.blur;send({blur})}
  previous="";paint()
}
function action(name){
  if(name==="expand"||name==="collapse")send({expanded:name==="expand"})
  else send({action:name})
}
drag.onmousedown=e=>{if(e.button===0&&!opts?.locked)void window.__TAURI__.window.getCurrentWindow().startDragging()}
addEventListener("resize",()=>{toolbar?.reposition();previous="";paint()})
document.addEventListener("pointerdown",e=>{if(!e.composedPath().includes(host))toolbar?.closePanel()})
bus.onmessage=({data})=>{
  if(data.kind!=="lyrics")return
  last=Date.now()
  if(!data.options){
    opts=track=clock=null;demo=false;hint=0;toolbar?.closePanel();paint();return
  }
  const opening=!opts||opts.locked&&!data.options.locked||demo!==data.demo
  if(opening)hint=last+8000
  opts=data.options;demo=data.demo
  if("track" in data)track=data.track
  clock=data.clock
  if(clock)hint=0
  if(data.cleared!==cleared&&!opening){hint=0;toolbar?.closePanel()}
  cleared=data.cleared
  if(!toolbar)toolbar=createLyricsToolbar(host,css,words,true,36,style,action)
  toolbar.update(opts);main.classList.toggle("locked",opts.locked)
  if(opening&&!demo)send({blur})
  paint()
}
setInterval(paint,100)
bus.postMessage({ready:"lyrics"})
