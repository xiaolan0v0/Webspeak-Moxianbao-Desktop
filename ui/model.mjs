export const origin = "https://ts.xiaolan0v0.online"
// Some Windows input providers omit the scan code. Prefer the physical key
// when present, and only recover keys accepted by the native shortcut parser.
function shortcutCode({code,key,keyCode,location}) {
  if (code && code !== "Unidentified") return code
  if (typeof key === "string") {
    if (/^[a-zA-Z]$/.test(key)) return "Key"+key.toUpperCase()
    if (/^[0-9]$/.test(key)) return (location===3?"Numpad":"Digit")+key
  }
  if (!Number.isInteger(keyCode)) return ""
  if (keyCode>=65 && keyCode<=90) return "Key"+String.fromCharCode(keyCode)
  if (keyCode>=48 && keyCode<=57) return "Digit"+(keyCode-48)
  if (keyCode>=96 && keyCode<=105) return "Numpad"+(keyCode-96)
  return ""
}
export function chord(event) {
  const {ctrlKey, altKey, shiftKey, metaKey} = event
  const code=shortcutCode(event)
  if (event.isComposing || metaKey || !(ctrlKey || altKey)) return null
  if (!/^(Key[A-Z]|Digit[0-9]|Numpad[0-9])$/.test(code)) return null
  return [ctrlKey && "Ctrl", altKey && "Alt", shiftKey && "Shift", code].filter(Boolean).join("+")
}
export const soundKey = key => typeof key === "string" && /^(server|local):[a-zA-Z0-9_-]{1,140}$/.test(key)
export function settings(saved={}) {
  const savedKey=typeof saved?.wheel==="string"?saved.wheel:""
  const wheel=!savedKey||/(^|\+)F\d{1,2}$/i.test(savedKey)?"Alt+Digit1":savedKey
  const percent=(n,d)=>Number.isInteger(n)&&n>=0&&n<=100?n:d
  return {mode:["channel","speakers"].includes(saved?.mode)?saved.mode:"off",
    self:saved?.self===true,bot:saved?.bot===true,x:percent(saved?.x,2),y:percent(saved?.y,50),
    wheel,enabled:saved?.enabled===true&&!!savedKey}
}
export function pageOf(items,index) {
  const count=Math.max(1,Math.ceil(items.length/8))
  const page=((index%count)+count)%count
  return {page,count,slots:items.slice(page*8,page*8+8)}
}
export function wheelDigit(event) {
  if(event.altKey||event.ctrlKey||event.shiftKey||event.metaKey||event.isComposing||event.repeat)return null
  if(!/^(Digit|Numpad)[0-8]$/.test(event.code)||event.key!==event.code.at(-1))return null
  return Number(event.key)
}
// A neutral release must never be interpreted as the explicit 0 (stop) key.
export function releaseSlot(wheel,session,slot) {
  if(!wheel?.hold||wheel.session!==session)return null
  return Number.isInteger(slot)&&slot>=1&&slot<=8&&wheel.slots[slot-1]?slot:9
}
export function wheelAction(state,slot,library,channel,broadcast) {
  if(!state||state.preview||!channel||state.broadcast!==broadcast) return null
  if(slot===0) return {type:"stop"}
  const key=state.slots[slot-1]?.key
  return soundKey(key)&&library.some(item=>item.key===key)?{type:"play",key}:null
}
export function placement(px,py,width,height) {
  const ratio=(p,span)=>Math.max(0,Math.min(100,Math.round(p*100/Math.max(1,span))))
  return {x:ratio(px,width),y:ratio(py,height)}
}

export function roster(frame) {
  if (!Array.isArray(frame?.members)) return null
  const members = frame.members.slice(0, 6).filter(m => Number.isSafeInteger(m?.id) && m.id > 0 && typeof m.name === "string")
    .map(m => ({name:m.name.slice(0,64), muted:m.muted === true, speaking:m.speaking === true && !m.muted}))
  return members.length ? {members, extra: Number.isSafeInteger(frame.extra) ? Math.max(0,frame.extra) : 0} : null
}

const cut = s => typeof s === "string" ? s.slice(0,512) : ""
export function readTrack(m) {
  if (!cut(m.trackId) || !Array.isArray(m.lyrics) || m.lyrics.length>5000) return null
  const lyrics = m.lyrics.filter(l => Number.isFinite(l?.timeMs) && l.timeMs >= 0 && cut(l.text))
    .map(l => ({timeMs:l.timeMs,text:cut(l.text),translation:cut(l.translation)})).sort((a,b)=>a.timeMs-b.timeMs)
  return {trackId:cut(m.trackId), title:cut(m.title), artist:cut(m.artist), durationMs:Number.isFinite(m.durationMs)?m.durationMs:0, lyrics}
}
export function readClock(m,track) {
  if (!track || m.trackId !== track.trackId || typeof m.playing !== "boolean"
      || !Number.isFinite(m.timestamp) || !Number.isFinite(m.positionMs) || m.positionMs<0) return null
  return {trackId:track.trackId, positionMs:m.positionMs, playing:m.playing, timestamp:m.timestamp}
}
export function lines(track, clock, now, options) {
  if (!track || clock?.trackId !== track.trackId || now-(clock.received??clock.timestamp) >= 18000) return ["",""]
  const time = clock.positionMs + (clock.playing ? Math.max(0,now-clock.timestamp) : 0)
  if (track.durationMs > 0 && time>=track.durationMs && clock.playing) return ["",""]
  let lo=0, hi=track.lyrics.length
  while(lo<hi) {
    const mid=(lo+hi)>>>1
    if (track.lyrics[mid].timeMs <= time+350) lo=mid+1
    else hi=mid
  }
  const line=track.lyrics[lo-1]
  if (!line) return [track.title,options.dual ? (options.bilingual && track.artist)||track.lyrics[0]?.text||"" : ""]
  const second=(options.bilingual && line.translation) || track.lyrics[lo]?.text || ""
  return [line.text, options.dual ? second : ""]
}
