// Sprach-Chat: WebRTC-Mesh über PeerJS. Jeder ist mit jedem direkt verbunden; es ruft immer die Seite
// mit der kleineren Peer-ID an. Stimmfilter wirken beim Empfänger.
import { createVoiceChain, prepareVoiceFx } from './voicefx.js';

export const MIC = { audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } };
const TICK = 80;       // ms, Sprech-Erkennung
const LOUD = 0.02;     // ab diesem Pegel spricht jemand
const QUIET = 0.01;    // darunter verstummt die Anzeige nach HOLD
const HOLD = 350;

export function micError(e) {
  const n = e?.name;
  if (n === 'NotAllowedError' || n === 'SecurityError')
    return 'Mikrofon-Zugriff verweigert. Erlaube das Mikrofon im Browser oder in den Windows-Datenschutzeinstellungen und tritt erneut bei.';
  if (n === 'NotFoundError' || n === 'OverconstrainedError') return 'Kein Mikrofon gefunden. Schließe eines an und versuche es erneut.';
  if (n === 'NotReadableError' || n === 'AbortError') return 'Das Mikrofon lässt sich nicht öffnen. Vielleicht benutzt es gerade ein anderes Programm.';
  return 'Das Mikrofon konnte nicht gestartet werden.';
}

export class VoiceChat {
  constructor({ makePeer, onLocalPeer = () => {}, onSpeaking = () => {}, onError = () => {} }) {
    Object.assign(this, { makePeer, onLocalPeer, onSpeaking, onError });
    this.state = { vc: {}, voiceFx: {}, me: null };
    this.muted = false;
    this.deafened = false;
    this.volumes = new Map();  // pid → 0..2
    this.links = new Map();    // peerId → Verbindung
    this.pending = new Map();  // peerId → Anruf von jemandem, der noch nicht in vc steht
    this.speaking = new Set();
    this.epoch = 0;            // zählt bei leave(), bricht laufende join() ab
    this.joined = false;
    this.joining = null;
    this.wake = () => { if (this.ctx && this.ctx.state === 'suspended') this.ctx.resume().catch(() => {}); };
    this.bye = () => this.leave();
  }

  // ---------- Beitreten und Verlassen ----------

  join() {
    if (this.joined) return Promise.resolve(true);
    if (!this.joining) {
      const p = this.joining = this.start().finally(() => { if (this.joining === p) this.joining = null; });
    }
    return this.joining;
  }

  async start() {
    const epoch = this.epoch;
    const gone = () => epoch !== this.epoch;
    if (!navigator.mediaDevices?.getUserMedia || !window.RTCPeerConnection || !window.AudioContext) {
      this.onError('Sprach-Chat geht hier nicht: Er braucht einen aktuellen Browser und eine sichere Verbindung (https oder localhost).');
      return false;
    }
    // Vor dem ersten await anlegen, solange der Klick noch zählt
    const ctx = this.ctx = new AudioContext({ latencyHint: 'interactive' });
    this.master = ctx.createGain();
    this.master.gain.value = this.deafened ? 0 : 1;
    this.master.connect(ctx.destination);
    this.masterMeter = this.meter(this.master);
    ctx.resume().catch(() => {});
    window.addEventListener('pointerdown', this.wake, true);
    window.addEventListener('keydown', this.wake, true);

    let mic;
    try {
      mic = await navigator.mediaDevices.getUserMedia(MIC);
    } catch (e) {
      if (!gone()) { this.leave(); this.onError(micError(e)); }
      return false;
    }
    if (gone()) { mic.getTracks().forEach((t) => t.stop()); return false; }
    this.useMic(mic);

    try {
      await prepareVoiceFx(ctx);
    } catch {
      if (!gone()) this.onError('Die Stimmfilter konnten nicht vollständig geladen werden.');
    }
    if (gone()) return false;

    try {
      await this.openPeer(epoch);
    } catch { /* wird gleich gemeldet */ }
    if (gone()) return false;
    if (!this.peer?.open) {
      this.leave();
      this.onError('Sprach-Chat: Der Vermittlungsserver ist nicht erreichbar.');
      return false;
    }

    this.joined = true;
    this.timer = setInterval(() => this.tick(), TICK);
    window.addEventListener('pagehide', this.bye);
    this.onLocalPeer(this.peer.id);
    this.reconcile();
    return true;
  }

  leave() {
    this.epoch++;
    this.joined = false;
    this.joining = null;
    clearInterval(this.timer);
    clearTimeout(this.reconnectTimer);
    clearTimeout(this.restartTimer);
    for (const p of this.pending.values()) { clearTimeout(p.timer); p.call.close(); }
    this.pending.clear();
    for (const id of [...this.links.keys()]) this.drop(id);
    const peer = this.peer;
    this.peer = null;
    peer?.destroy();
    this.mic?.getTracks().forEach((t) => { t.onended = null; t.stop(); });
    this.mic = this.micSource = this.micMeter = null;
    if (this.ctx && this.ctx.state !== 'closed') this.ctx.close().catch(() => {});
    this.ctx = this.master = this.masterMeter = null;
    window.removeEventListener('pointerdown', this.wake, true);
    window.removeEventListener('keydown', this.wake, true);
    window.removeEventListener('pagehide', this.bye);
    this.report(new Set());
  }

  useMic(stream) {
    this.mic = stream;
    this.micSource?.disconnect();
    this.micSource = this.ctx.createMediaStreamSource(stream);
    this.micMeter = this.meter(this.micSource);
    this.self = { until: 0 };
    const track = stream.getAudioTracks()[0];
    track.enabled = !this.muted;
    track.onended = () => this.replaceMic();
  }

  // Mikrofon abgezogen: ein anderes öffnen und in die laufenden Verbindungen einsetzen.
  async replaceMic() {
    const epoch = this.epoch;
    this.onError('Das Mikrofon wurde getrennt.');
    try {
      const stream = await navigator.mediaDevices.getUserMedia(MIC);
      if (epoch !== this.epoch) { stream.getTracks().forEach((t) => t.stop()); return; }
      this.useMic(stream);
      const track = stream.getAudioTracks()[0];
      for (const link of this.links.values())
        for (const s of link.call?.peerConnection?.getSenders() || []) if (s.track?.kind === 'audio') s.replaceTrack(track);
    } catch (e) {
      if (epoch === this.epoch) this.onError(micError(e));
    }
  }

  // ---------- Vermittlung ----------

  async openPeer(epoch) {
    const peer = await this.makePeer();
    if (epoch !== this.epoch) { peer.destroy(); return; }
    this.peer = peer;
    let tries = 0;
    peer.on('call', (call) => { if (this.peer === peer) this.incoming(call); });
    peer.on('open', () => { tries = 0; });
    peer.on('disconnected', () => {
      if (this.peer !== peer || peer.destroyed) return;
      if (tries === 3) this.onError('Verbindung zum Vermittlungsserver verloren – neuer Versuch läuft.');
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = setTimeout(() => {
        if (this.peer === peer && !peer.destroyed && peer.disconnected) peer.reconnect();
      }, Math.min(15000, 1000 * 2 ** tries++));
    });
    peer.on('error', (err) => {
      if (this.peer !== peer || err?.type !== 'peer-unavailable') return;
      for (const link of this.links.values())
        if (link.call && String(err.message).endsWith(link.peerId)) this.failed(link, link.call, true);
    });
    peer.on('close', () => { if (this.peer === peer && this.joined) this.restartPeer(); });
    if (peer.open) return;
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('timeout')), 15000);
      peer.on('open', () => { clearTimeout(timer); resolve(); });
      peer.on('error', (e) => { if (!peer.open) { clearTimeout(timer); reject(e); } });
      peer.on('close', () => { clearTimeout(timer); resolve(); }); // leave() während des Wartens
    });
  }

  // Die Vermittlung ist endgültig abgerissen: neue Peer-ID holen und allen mitteilen.
  restartPeer(delay = 2000) {
    const epoch = this.epoch;
    for (const id of [...this.links.keys()]) this.drop(id);
    this.peer = null;
    clearTimeout(this.restartTimer);
    this.restartTimer = setTimeout(async () => {
      try {
        await this.openPeer(epoch);
      } catch { /* nächster Versuch unten */ }
      if (epoch !== this.epoch) return;
      if (this.peer?.open) {
        this.onLocalPeer(this.peer.id);
        this.reconcile();
      } else {
        this.peer?.destroy();
        this.restartPeer(Math.min(30000, delay * 2));
      }
    }, delay);
  }

  // ---------- Verbindungen ----------

  update({ vc, voiceFx, me } = {}) {
    this.state = { vc: vc || {}, voiceFx: voiceFx || {}, me: me ?? this.state.me };
    this.reconcile();
  }

  wanted() {
    const map = new Map();
    for (const [pid, entry] of Object.entries(this.state.vc))
      if (pid !== this.state.me && entry?.peer && entry.peer !== this.peer?.id) map.set(entry.peer, pid);
    return map;
  }

  reconcile() {
    if (!this.joined || !this.peer) return;
    const wanted = this.wanted();
    for (const id of [...this.links.keys()]) if (!wanted.has(id)) this.drop(id);
    for (const [peerId, pid] of wanted) {
      let link = this.links.get(peerId);
      if (!link) {
        link = this.newLink(peerId, pid);
        if (this.peer.id < peerId) this.dial(link);
      }
      link.pid = pid;
      const held = this.pending.get(peerId);
      if (held) {
        clearTimeout(held.timer);
        this.pending.delete(peerId);
        this.accept(held.call, link);
      }
      this.applyEffect(link);
      this.applyVolume(link);
    }
  }

  newLink(peerId, pid) {
    const link = { peerId, pid, call: null, tries: 0, voice: { until: 0 }, fx: null, effect: null };
    this.links.set(peerId, link);
    return link;
  }

  dial(link) {
    if (this.links.get(link.peerId) !== link || !this.peer) return;
    const call = this.peer.disconnected ? null : this.peer.call(link.peerId, this.mic);
    if (!call) { this.retry(link); return; }
    this.bind(link, call);
    link.watchdog = setTimeout(() => {
      if (link.call === call && call.peerConnection?.connectionState !== 'connected') this.failed(link, call);
    }, 12000);
  }

  incoming(call) {
    const pid = this.joined ? this.wanted().get(call.peer) : undefined;
    if (pid !== undefined) {
      this.accept(call, this.links.get(call.peer) || this.newLink(call.peer, pid));
      return;
    }
    // Nur wer laut Spielstand im Sprach-Chat ist, bekommt unser Mikrofon. Der Stand kann noch unterwegs sein.
    const old = this.pending.get(call.peer);
    if (old) { clearTimeout(old.timer); old.call.close(); }
    this.pending.set(call.peer, { call, timer: setTimeout(() => { this.pending.delete(call.peer); call.close(); }, 15000) });
  }

  accept(call, link) {
    this.hangUp(link);
    this.bind(link, call);
    call.answer(this.mic);
    this.watch(link, call);
  }

  bind(link, call) {
    link.call = call;
    call.on('stream', (stream) => { if (link.call === call) this.attach(link, stream); });
    call.on('close', () => this.failed(link, call));
    call.on('error', () => this.failed(link, call));
    this.watch(link, call);
  }

  // Beim Angerufenen entsteht die RTCPeerConnection erst durch answer().
  watch(link, call) {
    const pc = call.peerConnection;
    if (!pc || pc.pnpWatched) return;
    pc.pnpWatched = true;
    pc.addEventListener('connectionstatechange', () => {
      if (pc.connectionState === 'failed') this.failed(link, call);
      else if (pc.connectionState === 'connected') link.tries = 0;
    });
  }

  // gone: die Gegenseite ist gar nicht (mehr) angemeldet, z. B. ein veralteter Eintrag – dann nicht warnen.
  failed(link, call, gone = false) {
    if (link.call !== call) return;
    this.hangUp(link);
    if (this.links.get(link.peerId) === link && this.peer && this.peer.id < link.peerId) this.retry(link, gone);
  }

  retry(link, gone = false) {
    if (link.tries === 3 && !gone)
      this.onError('Eine Sprachverbindung kommt nicht zustande. Möglicherweise blockiert das Netzwerk oder eine Firewall die direkte Verbindung.');
    clearTimeout(link.timer);
    link.timer = setTimeout(() => this.dial(link), Math.min(15000, 500 * 2 ** link.tries++));
  }

  hangUp(link) {
    const call = link.call;
    link.call = null;
    clearTimeout(link.watchdog);
    this.detach(link);
    call?.close();
  }

  drop(peerId) {
    const link = this.links.get(peerId);
    if (!link) return;
    this.links.delete(peerId);
    clearTimeout(link.timer);
    this.hangUp(link);
  }

  // ---------- Ton ----------

  attach(link, stream) {
    if (link.stream === stream || !this.ctx) return;
    this.detach(link);
    const ctx = this.ctx;
    link.stream = stream;
    // Chromium-Fehler: ferne WebRTC-Spuren liefern in Web Audio nur Ton, wenn sie auch an einem <audio> hängen.
    link.el = new Audio();
    link.el.muted = true;
    link.el.srcObject = stream;
    link.el.play().catch(() => {});
    link.source = ctx.createMediaStreamSource(stream);
    link.rawMeter = this.meter(link.source);
    link.volume = ctx.createGain();
    link.volume.connect(this.master);
    link.outMeter = this.meter(link.volume);
    this.applyVolume(link);
    this.applyEffect(link);
  }

  detach(link) {
    if (!link.stream) return;
    link.fx?.chain.stop();
    link.fx?.fader.disconnect();
    link.source.disconnect();
    link.volume.disconnect();
    link.el.pause();
    link.el.srcObject = null;
    link.stream = link.source = link.volume = link.el = link.fx = link.rawMeter = link.outMeter = null;
    link.effect = null;
  }

  // Effekt wechseln: nur der Web-Audio-Weg wird umgesteckt, kurz überblendet; die Verbindung bleibt.
  applyEffect(link) {
    const effect = this.state.voiceFx[link.pid] || '';
    if (!link.source || link.effect === effect) return;
    const ctx = this.ctx, now = ctx.currentTime, old = link.fx;
    const chain = createVoiceChain(ctx, link.source, effect);
    const fader = ctx.createGain();
    fader.gain.setValueAtTime(old ? 0 : 1, now);
    fader.gain.linearRampToValueAtTime(1, now + 0.06);
    chain.output.connect(fader);
    fader.connect(link.volume);
    link.fx = { chain, fader };
    link.effect = effect;
    if (old) {
      old.fader.gain.setValueAtTime(1, now);
      old.fader.gain.linearRampToValueAtTime(0, now + 0.06);
      setTimeout(() => { old.chain.stop(); old.fader.disconnect(); }, 90);
    }
  }

  applyVolume(link) {
    if (link.volume) link.volume.gain.value = this.volumes.get(link.pid) ?? 1;
  }

  setMuted(b) {
    this.muted = !!b;
    this.mic?.getAudioTracks().forEach((t) => { t.enabled = !this.muted; });
  }

  setDeafened(b) {
    this.deafened = !!b;
    if (this.master) this.master.gain.value = this.deafened ? 0 : 1;
  }

  // Lautstärke einer Person (0..2), bleibt auch nach Neuverbinden erhalten.
  setVolume(pid, v) {
    this.volumes.set(pid, Math.min(2, Math.max(0, Number(v) || 0)));
    for (const link of this.links.values()) if (link.pid === pid) this.applyVolume(link);
  }

  getVolume(pid) {
    return this.volumes.get(pid) ?? 1;
  }

  // ---------- Pegel und Sprech-Erkennung ----------

  meter(node) {
    const a = this.ctx.createAnalyser();
    a.fftSize = 1024;
    a.samples = new Float32Array(a.fftSize);
    node.connect(a);
    return a;
  }

  rms(meter) {
    if (!meter) return 0;
    meter.getFloatTimeDomainData(meter.samples);
    let sum = 0;
    for (const v of meter.samples) sum += v * v;
    return Math.sqrt(sum / meter.samples.length);
  }

  // Aktueller Pegel: einer Person (nach Filter und Lautstärke) oder ohne pid alles, was man hört.
  level(pid) {
    if (pid === undefined) return this.rms(this.masterMeter);
    for (const link of this.links.values()) if (link.pid === pid) return this.rms(link.outMeter);
    return 0;
  }

  tick() {
    const now = performance.now(), active = new Set();
    const probe = (id, meter, st) => {
      const level = this.rms(meter);
      if (level > LOUD || (level > QUIET && now < st.until)) st.until = now + HOLD;
      if (now < st.until) active.add(id);
    };
    const { me, vc } = this.state;
    if (me && !this.muted) probe(me, this.micMeter, this.self);
    for (const link of this.links.values())
      if (link.rawMeter && link.effect !== 'silence' && !vc[link.pid]?.muted) probe(link.pid, link.rawMeter, link.voice);
    this.report(active);
  }

  report(set) {
    if (set.size === this.speaking.size && [...set].every((id) => this.speaking.has(id))) return;
    this.speaking = set;
    this.onSpeaking(new Set(set));
  }
}
