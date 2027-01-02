import {origin,chord,soundKey,roster,readTrack,readClock,settings,pageOf,wheelAction,wheelDigit,releaseSlot,placement} from "./model.mjs"
const $=id=>document.getElementById(id)
const {invoke}=window.__TAURI__.core
const layers=new BroadcastChannel("mxb.desktop.v1")
const storageKey="mxb.desktop.settings.2"
let stored
try { stored=JSON.parse(localStorage.getItem(storageKey)??localStorage.getItem("mxb.desktop.settings.1")) } catch {}
const cfg=settings(stored)
const save=()=>localStorage.setItem(storageKey,JSON.stringify(cfg))
let status="offline",lastRoster=0,frame=null,opts=null,track=null,clock=null
let voice,lyrics,sounds,library=[],broadcast=false,ready=false,catalog=false
let noticeTimer,demo=false,demoTimer,heartbeat,lyricTimer,lyricReady=false
let expanded=false,blur=0,lyricVisible=true,cleared=0
let wheel=null,sequence=0,wheelTimer,hotkey,draft,recording=false
const connected=()=>["connected","muted"].includes(status)&&Date.now()-lastRoster<15000
function notice(text) {
  $("notice").textContent=text
  $("notice").hidden=false
  clearTimeout(noticeTimer)
  noticeTimer=setTimeout(()=>{ $("notice").hidden=true },3900)
}
function message(port,data) { port?.postMessage(data) }
function disconnect(port) { message(port,{type:"disconnect"});port?.close() }
function channel(type,version,extra,receive) {
  const {port1,port2}=new MessageChannel()
  port1.onmessage=({data})=>{ if(data && typeof data==="object") receive(data,port1) }
  $("site").contentWindow.postMessage({type,version,...extra},origin,[port2])
  return port1
}

function showStatus(){
  $("status").textContent=!lastRoster?"等待站点响应":
    ({offline:"未加入频道",connected:"已连接",muted:"已闭麦",unknown:"语音状态未知"})[status]
  $("status").dataset.state=status
  $("hint").textContent=status==="unknown"?"暂时无法获取频道状态，正在重连":
    opts?.locked?"在点歌台点击带锁的「词」解锁歌词":
    cfg.mode==="off"?"从点歌台的「词」打开悬浮歌词":"切换应用时，语音覆盖层仍显示在主屏幕"
  $("bridge").textContent=lastRoster&&ready&&catalog?"桌面功能已连接":"正在连接桌面功能"
  $("keyHint").hidden=!cfg.enabled||hotkey==null
  $("keyHint").textContent=keyLabel(cfg.wheel)
}

const previous={},tasks={}
function display(kind,visible,locked=false,extra={},force=false){
  const args={kind,visible,locked,x:kind==="voice"?cfg.x:50,y:kind==="voice"?cfg.y:50,...extra}
  const hash=JSON.stringify(args)
  if(!force&&previous[kind]===hash)return
  previous[kind]=hash
  tasks[kind]=(tasks[kind]||Promise.resolve()).then(()=>invoke("set_layer",args)).catch(error=>{
    delete previous[kind]
    notice("窗口打开失败 "+error)
    if(visible&&kind==="lyrics"&&opts)lyricAction("fallback")
    if(visible&&kind==="wheel")closeWheel()
  })
}
function sendVoice(force=false){
  const data=demo?{members:[{name:"魔仙堡 · 预览",speaking:true},{name:"小星星",muted:true}],extra:0}:frame
  const visible=!!data&&(demo||connected()&&cfg.mode!=="off")
  display("voice",visible,true,{},force&&visible)
  layers.postMessage({kind:"voice",frame:visible?data:null,x:cfg.x,y:cfg.y})
}
function layoutLyrics(){
  const show=demo||!!opts&&connected()&&lyricVisible
  display("lyrics",show,demo||!!opts?.locked,{expanded:!demo&&expanded,blur:demo?0:blur})
  if(show&&!lyricReady&&!lyricTimer){
    lyricTimer=setTimeout(()=>{
      lyricTimer=null
      if(!lyricReady&&opts&&!demo)lyricAction("fallback")
    },8000)
  }
}
function sendLyrics(withTrack=true){
  layoutLyrics()
  const options=demo?{dual:true,bilingual:true,locked:true}:connected()?opts:null
  const packet={kind:"lyrics",options,clock,demo,cleared}
  if(withTrack) packet.track=track
  layers.postMessage(packet)
}
function endDemo() {
  if (!demo) return
  demo=false
  clearTimeout(demoTimer)
  $("preview").textContent="预览 10 秒"
  sendVoice();sendLyrics()
}
$("preview").onclick=()=>{
  if(demo) return endDemo()
  demo=true
  $("preview").textContent="结束预览"
  sendVoice();sendLyrics()
  demoTimer=setTimeout(endDemo,10000)
}
function lyricAction(action) {message(lyrics,{type:"action",action})}

layers.onmessage=({data})=>{
  if(data?.ready==="voice")sendVoice()
  if(data?.ready==="lyrics"){
    lyricReady=true;clearTimeout(lyricTimer);lyricTimer=null;sendLyrics()
  }
  if(data?.ready==="wheel"){cacheWheel();renderWheel()}
  if(data?.kind==="wheel-input"&&wheel&&data.session===wheel.session){
    if(data.code===12||data.code===13)turn(data.code===12?-1:1,"dom")
    else if(data.page!==wheel.page)return
    else if(wheel.hold&&data.confirm)confirmWheel(data.session,data.code)
    else if(!wheel.hold||data.code===9)control(data.code)
  }
  if(!demo&&opts&&data?.kind==="lyric-ui"){
    if(typeof data.visible==="boolean")lyricVisible=data.visible
    if(typeof data.expanded==="boolean")expanded=data.expanded&&!opts.locked
    if([0,1,2].includes(data.blur))blur=data.blur
    if(["dual","translate","web","lock","close"].includes(data.action))lyricAction(data.action)
    layoutLyrics()
  }
}
function resetLyrics(){
  opts=track=clock=null;expanded=false;lyricVisible=true
  clearTimeout(lyricTimer);lyricTimer=null
  showStatus();sendLyrics()
}
function watchVoice(){
  clearTimeout(heartbeat)
  disconnect(voice);frame=null
  const timeout=()=>{
    if(status!=="offline")status="unknown"
    frame=null;closeWheel();cacheWheel();showStatus();sendVoice();sendLyrics()
    heartbeat=setTimeout(watchVoice,30000)
  }
  heartbeat=setTimeout(timeout,12000)
  voice=channel("ysumcl.overlay.connect",2,{mode:cfg.mode,hideSelf:cfg.self,hideBot:cfg.bot},(m,p)=>{
    if(p!==voice||m.type!=="roster"||!["offline","connected","muted"].includes(m.status))return
    clearTimeout(heartbeat);heartbeat=setTimeout(timeout,15000)
    const before=connected()
    lastRoster=Date.now();status=m.status
    frame=connected()?roster(m.frame):null
    if(!connected()){
      track=clock=null
      if(!wheel?.preview)closeWheel()
    }
    if(before!==connected()){
      cacheWheel()
      if(opts){lyricVisible=true;sendLyrics()}
    }
    showStatus();sendVoice()
  })
  voice.onmessageerror=timeout
  sendVoice()
}
function connect(){
  closeWheel()
  disconnect(lyrics);disconnect(sounds)
  ready=catalog=false;status="offline";lastRoster=0;library=[]
  cacheWheel()
  resetLyrics();watchVoice()
  lyrics=channel("ysumcl.lyrics.connect",2,{},(m,p)=>{
    if(p!==lyrics)return
    if(m.type==="ready"&&m.version===2){ready=true;showStatus();return}
    if(!ready)return
    if(m.type==="state"){
      if(!["desktop","dual","locked","bilingual"].every(k=>typeof m[k]==="boolean"))return
      if(!m.desktop)return resetLyrics()
      if(!opts||opts.locked&&!m.locked)lyricVisible=true
      if(m.locked)expanded=false
      opts={dual:m.dual,locked:m.locked,bilingual:m.bilingual,canSwitch:true}
      showStatus();sendLyrics()
    }else if(opts&&m.type==="track"){
      const next=readTrack(m)
      if(next?.trackId!==track?.trackId)clock=null
      track=next;sendLyrics()
    }else if(opts&&m.type==="playback"){
      const next=readClock(m,track)
      if(next){clock={...next,received:Date.now()};sendLyrics(false)}
    }else if(m.type==="clear"){
      clock=track=null;cleared++;sendLyrics()
    }
  })
  sounds=channel("mxb.soundboard.connect",1,{},(m,p)=>{
    if(p!==sounds||m.type!=="sounds"||!Array.isArray(m.items))return
    const items=m.items.slice(0,1000).filter(i=>soundKey(i?.key)&&typeof i.name==="string")
    if(wheel&&(broadcast!==m.broadcast||JSON.stringify(library)!==JSON.stringify(items)))closeWheel()
    catalog=true;library=items;broadcast=m.broadcast===true
    showStatus();routing();warm()
  })
}
setInterval(()=>{
  if(demo||frame)sendVoice(true)
  if(demo||opts)sendLyrics(false)
},3500)

function updateMarker(){
  const marker=$("marker")
  Object.assign(marker.style,{left:cfg.x+"%",top:cfg.y+"%",transform:"translate(-"+cfg.x+"%,-"+cfg.y+"%)"})
  marker.classList.toggle("right",cfg.x>50)
}
function move(x,y){
  cfg.x=Math.max(0,Math.min(100,x));cfg.y=Math.max(0,Math.min(100,y))
  updateMarker();save();sendVoice()
}
function setupOverlay(){
  updateMarker()
  function anchor(){
    const box=$("settings").getBoundingClientRect()
    $("display").style.left=Math.max(6,box.right-272)+"px"
  }
  anchor();window.addEventListener("resize",anchor)
  $("mode").value=cfg.mode
  $("mode").onchange=e=>{
    cfg.mode=e.target.value;save();showStatus()
    if(voice)watchVoice()
  }
  for(const id of ["self","bot"]){
    $(id).checked=cfg[id]
    $(id).onchange=()=>{
      cfg[id]=$(id).checked;save()
      message(voice,{type:"filters",hideSelf:cfg.self,hideBot:cfg.bot})
    }
  }
  $("reset").onclick=()=>move(2,50)
  const screen=$("position"),marker=$("marker")
  let grabX,grabY
  screen.onpointerdown=screen.onpointermove=e=>{
    if(!e.isPrimary)return
    const box=marker.getBoundingClientRect()
    if(e.type==="pointerdown"){
      if(e.button!==0)return
      screen.setPointerCapture(e.pointerId)
      const grabbed=marker.contains(e.target)
      grabX=grabbed?e.clientX-box.left:box.width/2
      grabY=grabbed?e.clientY-box.top:box.height/2
    }else if(!screen.hasPointerCapture(e.pointerId))return
    const area=screen.getBoundingClientRect()
    const pos=placement(e.clientX-area.left-grabX,e.clientY-area.top-grabY,area.width-box.width,area.height-box.height)
    move(pos.x,pos.y)
  }
  screen.onkeydown=e=>{
    const step={ArrowUp:[0,-1],ArrowDown:[0,1],ArrowLeft:[-1,0],ArrowRight:[1,0]}[e.key]
    if(step){e.preventDefault();move(cfg.x+step[0],cfg.y+step[1])}
  }
}

// The website owns playback. A wheel session is a read-only snapshot of its
// current list and route. Ignore delayed input after closing or changing pages.
let page=0,lastScroll=null
function wheelPage(){
  const empty=library.length?"":catalog?"暂无音效":"正在连接音效板"
  return {...pageOf(library,page),empty,broadcast}
}
function cacheWheel(){
  // Only the visible page is needed for the background window's first frame.
  layers.postMessage({kind:"wheel-cache",state:{
    ...wheelPage(),preview:$("panel").open||!connected()||!library.length
  }})
}
function warm(){
  cacheWheel()
  const entries=wheel?.slots??(cfg.enabled?pageOf(library,page).slots:[])
  message(sounds,{type:"warm",keys:entries.map(item=>item.key)})
}
function renderWheel(){
  if(wheel) layers.postMessage({kind:"wheel",state:wheel})
}
function closeWheel(){
  if(!wheel)return
  const {session,returnToPanel:back}=wheel
  wheel=null;clearTimeout(wheelTimer)
  display("wheel",false,false,{session})
  layers.postMessage({kind:"wheel",session,state:null})
  if(back&&!$("panel").open)$("panel").showModal()
}
function openWheel(preview=false,returnToPanel=false,native=null){
  if(wheel){
    closeWheel()
    if(!native)return
  }
  if(!preview&&!connected())return notice("请先加入语音频道")
  endDemo()
  const session=native?.session??++sequence
  wheel={session,preview:preview||!library.length,returnToPanel,buttons:0,...native,...wheelPage()}
  lastScroll=null
  if(!native)display("wheel",true,false,{session})
  wheelTimer=setTimeout(closeWheel,15000)
  renderWheel();warm()
}
function turn(dir,source){
  if(!wheel||wheel.count<2)return
  const now=performance.now()
  // Use one source for a burst. Switching on every duplicate is unreliable
  // when several notches arrive before the other window paints a frame.
  if(source!=="key"&&lastScroll&&lastScroll.source!==source&&now-lastScroll.at<110)return
  // A page key and an immediate wheel movement are two distinct inputs.
  lastScroll=source==="key"?null:{source,at:now}
  Object.assign(wheel,pageOf(library,wheel.page+dir))
  page=wheel.page;renderWheel();warm()
}
// Native and WebView confirmations may both arrive for a single click.
function confirmWheel(session,slot){
  const code=releaseSlot(wheel,session,slot)
  if(code!==null)control(code)
}
function control(code){
  if(!wheel)return
  if(code===9)return closeWheel()
  if(code===10||code===11)return turn(code===10?-1:1,"key")
  if(code===12||code===13)return turn(code===12?-1:1,"raw")
  if(!Number.isInteger(code)||code<0||code>8||code&&!wheel.slots[code-1])return
  const action=wheelAction(wheel,code,library,connected(),broadcast)
  const label=code?wheel.slots[code-1].name:"停止音效"
  const preview=wheel.preview
  closeWheel()
  if(preview){
    const result="预览 · "+label+"（未播放）"
    notice(result)
    if($("panel").open)$("previewResult").textContent=result
  }
  else if(action)message(sounds,action)
}
// The focused shell can also receive a plain keydown during a preview.
// Native and local selections share control(), which consumes the session once.
window.addEventListener("keydown",e=>{
  if(!wheel||wheel.hold)return
  const code=wheelDigit(e)
  if(code===null||!(wheel.buttons&(1<<code)))return
  e.preventDefault()
  control(code)
},true)
function routing(){
  $("routing").classList.toggle("warn",broadcast)
  $("routing").textContent=!catalog?"正在读取音效板…":broadcast?"当前播入频道，闭麦时也会发送。可在音效板切换为仅本地。":"当前仅本地播放。可在音效板切换为播入频道。"
  $("total").textContent=library.length+" 个音效 · "+Math.ceil(library.length/8)+" 页"
  $("tryWheel").disabled=!library.length
}
function keyLabel(key){return key.replace(/Key|Digit/g,"").replace("Numpad","小键盘 ")}
const record=$("record")
function endRecord(){
  recording=false
  record.textContent=keyLabel(draft)||"录制快捷键"
}
$("keys").onclick=()=>{
  closeWheel();endDemo();draft=cfg.wheel;endRecord()
  $("enabled").checked=cfg.enabled
  $("previewResult").textContent=""
  $("error").textContent=""
  routing();$("panel").showModal();cacheWheel()
}
$("close").onclick=()=>$("panel").close()
$("panel").onclose=()=>{endRecord();cacheWheel()}
$("refresh").onclick=()=>message(sounds,{type:"refresh"})
$("tryWheel").onclick=()=>{
  $("panel").close();openWheel(true,true)
}
record.onclick=()=>{recording=true;record.textContent="请按组合键…";$("error").textContent=""}
record.onblur=endRecord
window.addEventListener("blur",()=>{if(recording)endRecord()})
record.onkeydown=e=>{
  if(!recording||e.key==="Tab")return
  e.preventDefault()
  if(e.key==="Escape"){endRecord();return}
  if(e.repeat||e.isComposing||["Control","Alt","Shift","AltGraph","Meta"].includes(e.key))return
  const value=chord(e)
  if(!value){$("error").textContent="请用 Ctrl 或 Alt 搭配字母或数字，不支持 F 区按键。";return}
  draft=value;endRecord();$("error").textContent=""
}
async function register(key,enabled){
  const ids=await invoke("configure_keys",{keys:enabled?[key]:[]})
  hotkey=ids[0]
}
$("save").onclick=async()=>{
  $("save").disabled=true
  try {
    const enabled=$("enabled").checked
    await register(draft,enabled)
    cfg.wheel=draft;cfg.enabled=enabled
    save();showStatus();warm();$("panel").close()
    notice(enabled?"按住 "+keyLabel(cfg.wheel)+" 选择音效，松开播放":"已停用轮盘快捷键")
  }catch(e){$("error").textContent=String(e)}
  finally{$("save").disabled=false}
}
async function initKeys(){
  const {listen}=window.__TAURI__.event
  await listen("wheel-inputs",({payload:[id,buttons,raw,trigger]})=>{
    if(id>=0x80000000&&wheel?.session!==id){
      if(recording||(trigger!=null&&trigger!==hotkey)){
        if(recording){draft=cfg.wheel;endRecord()}
        display("wheel",false,false,{session:id})
        return
      }
      return openWheel(trigger==null||$("panel").open||!connected(),false,{session:id,buttons,raw,hold:trigger!=null})
    }
    if(wheel?.session!==id)return
    Object.assign(wheel,{buttons,raw});renderWheel()
  })
  await listen("wheel-control",({payload:[id,code]})=>{if(wheel?.session===id)control(code)})
  await listen("wheel-release",({payload:[id,slot]})=>confirmWheel(id,slot))
  await register(cfg.wheel,cfg.enabled);showStatus()
  if(stored?.wheel&&stored.wheel!==cfg.wheel){
    save()
    if(cfg.enabled)notice("不支持 F 区按键，轮盘快捷键已改为 "+keyLabel(cfg.wheel))
  }
}
setupOverlay()
initKeys().catch(err=>notice("轮盘快捷键未生效 "+err))
$("site").onload=connect
$("site").src=origin+"/"
window.addEventListener("pagehide",()=>{
  closeWheel()
  for(const port of [voice,lyrics,sounds])disconnect(port)
  layers.postMessage({kind:"voice",frame:null})
  layers.postMessage({kind:"lyrics",options:null})
})
