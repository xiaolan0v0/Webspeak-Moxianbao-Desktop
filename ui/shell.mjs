import {origin, chord, soundKey, validateBindings, roster, readTrack, readClock} from "./model.mjs"

const $ = id => document.getElementById(id)
const {invoke} = window.__TAURI__.core
const layers = new BroadcastChannel("mxb.desktop.v1")
const storageKey = "mxb.desktop.settings.1"
let stored
try { stored=JSON.parse(localStorage.getItem(storageKey)) } catch {}
const cfg = {mode:"off", self:false, bot:false, x:2, y:50, size:34, enabled:false, rows:[], ...stored}
const save = () => localStorage.setItem(storageKey, JSON.stringify(cfg))
let status="offline", lastRoster=0, frame=null, opts=null, track=null, clock=null
let voice,lyrics,sounds, library=[], broadcast=false, ready=false, catalog=false
let draft=[], recording=null, shortcuts=new Map(), noticeTimer, demo=false, demoTimer
const connected = () => status!=="offline" && Date.now()-lastRoster < 15000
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
function showStatus() {
  $("status").textContent = !lastRoster ? "等待站点响应" :
    ({offline:"未加入频道",connected:"已连接",muted:"已闭麦"})[status]
  $("status").dataset.state=status
  $("voice").setAttribute("aria-pressed",String(cfg.mode!=="off"))
  $("lyrics").setAttribute("aria-pressed",String(!!opts))
  $("lyricTitle").textContent = opts?.locked ? "解锁歌词" : "桌面歌词"
  $("bridge").textContent = [lastRoster>0,ready,catalog].every(Boolean) ? "桌面功能已连接" : "正在连接桌面功能"
}

const previous={}, tasks={}
function display(kind,visible,locked=false) {
  const args={kind,visible,locked,x:kind==="voice"?cfg.x:50,y:kind==="voice"?cfg.y:91}
  const hash=JSON.stringify(args)
  if(previous[kind]===hash) return
  previous[kind]=hash
  tasks[kind]=(tasks[kind]||Promise.resolve()).then(()=>invoke("set_layer",args)).catch(err=>{
    delete previous[kind]
    notice("窗口打开失败 " + err)
    if(kind==="lyrics" && opts) lyricAction("fallback")
  })
}
function sendVoice() {
  const data=demo ? {members:[{name:"魔仙堡 · 预览",speaking:true},{name:"小星星",muted:true}],extra:0} : frame
  const visible=!!data && (demo || (connected() && cfg.mode!=="off"))
  display("voice",visible,true)
  layers.postMessage({kind:"voice",frame:visible?data:null,right:cfg.x>50})
}
function sendLyrics(withTrack=true) {
  const state=demo?{dual:true,bilingual:true,locked:true}:connected()?opts:null
  display("lyrics",!!state,!!state?.locked)
  const packet={kind:"lyrics",options:state,size:cfg.size,clock,demo}
  if (withTrack) packet.track=track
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
  if(data?.ready==="voice") sendVoice()
  if(data?.ready==="lyrics") sendLyrics()
  if(!demo && opts && ["dual","translate","web","lock","close"].includes(data?.action)) lyricAction(data.action)
}
function resetLyrics() {
  opts=track=clock=null
  showStatus()
  sendLyrics()
}
function watchVoice() {
  disconnect(voice)
  frame=null
  voice=channel("ysumcl.overlay.connect",2,{mode:cfg.mode,hideSelf:cfg.self,hideBot:cfg.bot},(m,p)=>{
    if (p!==voice || m.type!=="roster" || !["offline","connected","muted"].includes(m.status)) return
    const wasConnected=connected()
    lastRoster=Date.now()
    status=m.status
    frame=connected()?roster(m.frame):null
    if (!connected()) track=clock=null
    if (opts && wasConnected!==connected()) sendLyrics()
    showStatus()
    sendVoice()
  })
  sendVoice()
}
function connect() {
  disconnect(lyrics); disconnect(sounds)
  ready=catalog=false;status="offline";lastRoster=0;library=[]
  resetLyrics()
  watchVoice()
  lyrics=channel("ysumcl.lyrics.connect",2,{},(m,p)=>{
    if (p!==lyrics) return
    if(m.type==="ready" && m.version===2) {ready=true;showStatus();return}
    if(!ready) return
    if(m.type==="state") {
      if(m.desktop!==true) return resetLyrics()
      opts={dual:m.dual===true,locked:m.locked===true,bilingual:m.bilingual===true}
      showStatus();sendLyrics()
    } else if(opts && m.type==="track") {
      const next=readTrack(m)
      if (next?.trackId!==track?.trackId) clock=null
      track=next
      sendLyrics()
    } else if(opts && m.type==="playback") {
      const next=readClock(m,track)
      if(next) {clock=next;sendLyrics(false)}
    } else if(m.type==="clear") {track=clock=null;sendLyrics()}
  })
  sounds=channel("mxb.soundboard.connect",1,{},(m,p)=>{
    if(p!==sounds || m.type!=="sounds" || !Array.isArray(m.items)) return
    catalog=true
    library=m.items.slice(0,1000).filter(i=>soundKey(i?.key)&&typeof i.name==="string")
    broadcast=m.broadcast===true
    showStatus()
    if($("panel").open && !$("bindings").hidden && !recording) renderRows()
  })
  warm()
}
setInterval(()=>{
  if(lastRoster && Date.now()-lastRoster>15000) {
    lastRoster=0;status="offline";frame=null
    resetLyrics();connect()
  }
  if(demo || frame) sendVoice()
  if(demo || opts) sendLyrics(false)
},3500)

$("voice").onclick=()=>{
  cfg.mode=cfg.mode==="off"?"channel":"off"
  $("mode").value=cfg.mode
  save();showStatus()
  if(voice) watchVoice()
  if(cfg.mode!=="off" && !connected()) notice("已开启，加入语音频道后显示成员")
}
$("lyrics").onclick=()=>{
  endDemo()
  if(!ready || !connected()) return notice("请先加入魔仙堡语音频道")
  lyricAction(opts?(opts.locked?"unlock":"close"):"open")
}
function updateControls() {
  for(const id of ["mode","self","bot","x","y","size"]) {
    const input=$(id)
    if(input.type==="checkbox") input.checked=cfg[id]
    else input.value=cfg[id]
    if(input.type==="range") $(id+"o").textContent=input.value+(id==="size"?" px":"%")
    input.oninput=()=>{
      cfg[id]=input.type==="range"?Number(input.value):input.type==="checkbox"?input.checked:input.value
      if(input.type==="range") $(id+"o").textContent=input.value+(id==="size"?" px":"%")
      save();showStatus()
      if(id==="mode" && voice) watchVoice()
      else if(id==="self" || id==="bot") message(voice,{type:"filters",hideSelf:cfg.self,hideBot:cfg.bot})
      else if(id==="size") sendLyrics(false)
      else sendVoice()
    }
  }
}

function warm() {
  message(sounds,{type:"warm",keys:cfg.enabled?cfg.rows.map(r=>r.action).filter(soundKey):[]})
}
async function applyRows(rows,enabled) {
  const keys=validateBindings(rows)
  const ids=await invoke("configure_keys",{keys:enabled?keys:[]})
  shortcuts=new Map(ids.map((id,i)=>[id,rows[i]]))
}
function assign(row,key) {
  row.key=key
  recording=null
  $("error").textContent=""
  renderRows()
}
function renderRows() {
  $("routing").textContent = !catalog ? "正在读取音效板…" :
    (broadcast?"当前播入频道，闭麦时也会发送。":"当前仅本地播放。")+"可在音效板切换。快捷键仅在已连接时播放。"
  $("rows").replaceChildren()
  draft.forEach((row,index)=>{
    const line=document.createElement("div")
    line.className="binding"
    const select=document.createElement("select")
    select.setAttribute("aria-label","音效 "+(index+1))
    select.add(new Option("选择音效",""))
    select.add(new Option("停止全部音效","stop"))
    for(const item of library) select.add(new Option((item.key.startsWith("local:")?"本地 · ":"服务器 · ")+item.name,item.key))
    if(row.action && row.action!=="stop" && !library.some(i=>i.key===row.action)) select.add(new Option("音效不可用 · "+row.action,row.action))
    select.value=row.action
    select.onchange=()=>{row.action=select.value}
    const button=document.createElement("button")
    button.className="shortcut"
    const label=row.key.replace(/Key|Digit/g,"").replace("Numpad","小键盘 ")||"录制快捷键"
    button.textContent=label
    button.onclick=()=>{recording=row;$("error").textContent="";button.textContent="请按组合键…"}
    button.onblur=()=>{if(recording===row) recording=null;button.textContent=label}
    button.onkeydown=e=>{
      if(recording!==row || e.key==="Tab") return
      e.preventDefault()
      if(e.key==="Escape") {button.blur();return}
      if(e.repeat || e.isComposing || ["Alt","Control","Shift","Meta","AltGraph"].includes(e.key)) return
      const value=chord(e)
      if(!value) $("error").textContent="请使用 Ctrl 或 Alt 加字母或数字，或选用功能键。"
      else assign(row,value)
    }
    const remove=document.createElement("button")
    remove.textContent="删除"
    remove.onclick=()=>{draft.splice(index,1);renderRows()}
    line.append(select,button,remove)
    $("rows").append(line)
  })
}
function tab(keys) {
  $("displayTab").setAttribute("aria-pressed",String(!keys))
  $("keysTab").setAttribute("aria-pressed",String(keys))
  $("display").hidden=keys
  $("bindings").hidden=!keys
  if(keys) {endDemo();renderRows()}
}
function openPanel(keys) {
  draft=structuredClone(cfg.rows)
  if(!draft.length) draft.push({key:"",action:"stop"})
  $("enabled").checked=cfg.enabled
  $("error").textContent=""
  tab(keys)
  $("panel").showModal()
}
$("keys").onclick=()=>openPanel(true)
$("settings").onclick=()=>openPanel(false)
$("displayTab").onclick=()=>tab(false)
$("keysTab").onclick=()=>tab(true)
$("close").onclick=()=>$("panel").close()
$("panel").onclose=()=>{recording=null;endDemo()}
$("refresh").onclick=()=>message(sounds,{type:"refresh"})
$("add").onclick=()=>{
  draft.push({action:"",key:""})
  renderRows()
  $("rows").lastElementChild.scrollIntoView({block:"nearest"})
}
$("save").onclick=async()=>{
  $("save").disabled=true
  try {
    const rows=structuredClone(draft).filter(r=>r.key || (r.action && r.action!=="stop"))
    const enabled=$("enabled").checked
    if(enabled && !rows.length) throw Error("请先录制快捷键")
    await applyRows(rows,enabled)
    cfg.enabled=enabled;cfg.rows=rows
    save();warm();$("panel").close()
    notice(enabled?"已应用 "+rows.length+" 个快捷键":"已停用全局快捷键")
  } catch(err) {$("error").textContent=String(err)}
  finally {$("save").disabled=false}
}
async function initKeys() {
  await window.__TAURI__.event.listen("shortcut",({payload})=>{
    const row=shortcuts.get(payload)
    if(!row) return
    if(recording) return assign(recording,row.key)
    if(row.action==="stop") return message(sounds,{type:"stop"})
    if($("panel").open || !connected() || !catalog) return
    if(!library.some(item=>item.key===row.action)) return notice("绑定的音效已失效，请重新选择")
    message(sounds,{type:"play",key:row.action})
  })
  await applyRows(cfg.rows,cfg.enabled)
}
updateControls()
initKeys().catch(e=>notice("快捷键未生效 "+e))
$("site").onload=connect
$("site").src=origin+"/"
window.addEventListener("pagehide",()=>{
  for(const port of [voice,lyrics,sounds]) disconnect(port)
  layers.postMessage({kind:"voice",frame:null})
  layers.postMessage({kind:"lyrics",options:null})
})
