export const origin = "https://ts.xiaolan0v0.online"
export function chord(event) {
  const {code, ctrlKey, altKey, shiftKey, metaKey} = event
  const fn = /^F([1-9]|1[013-9]|2[0-4])$/.test(code)
  if (metaKey || (code === "F4" && altKey)) return null
  if (!fn && (!(ctrlKey || altKey) || !/^(Key[A-Z]|Digit[0-9]|Numpad[0-9])$/.test(code))) return null
  return [ctrlKey && "Ctrl", altKey && "Alt", shiftKey && "Shift", code].filter(Boolean).join("+")
}
export const soundKey = key => typeof key === "string" && /^(server|local):[a-zA-Z0-9_-]{1,140}$/.test(key)
export function validateBindings(rows) {
  const seen = new Set()
  if (rows.length > 64) throw Error("最多绑定 64 个快捷键")
  for (const row of rows) {
    if (row.action !== "stop" && !soundKey(row.action)) throw Error("请选择音效")
    if (!row.key) throw Error("请录制快捷键或删除空行")
    if (seen.has(row.key)) throw Error("快捷键重复 " + row.key)
    seen.add(row.key)
  }
  return rows.map(r => r.key)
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
  if (!track || clock?.trackId !== track.trackId || now-clock.timestamp > 15000) return ["等待播放", ""]
  const time = clock.positionMs + (clock.playing ? Math.max(0,now-clock.timestamp) : 0)
  if (track.durationMs > 0 && time>=track.durationMs && clock.playing) return ["等待播放",""]
  let lo=0, hi=track.lyrics.length
  while(lo<hi) {
    const mid=(lo+hi)>>>1
    if (track.lyrics[mid].timeMs <= time+350) lo=mid+1
    else hi=mid
  }
  const line=track.lyrics[lo-1]
  if (!line) return [track.title,options.dual ? track.artist : ""]
  const second=(options.bilingual && line.translation) || track.lyrics[lo]?.text || ""
  return [line.text, options.dual ? second : ""]
}
