// A short sound at the end of a countdown, made here: no file, no permission. It
// is only an extra: where it does not work, nothing is said and nothing breaks.

const Sound = globalThis.AudioContext ?? globalThis.webkitAudioContext;
/** Three beeps, to be heard over a cooker hood. */
const BEEPS = 3;
const BEEP_S = 0.18;
const EVERY_S = 0.32;
const TONE_HZ = 1760;

/** Can this browser make a sound at all? */
export const canRing = Boolean(Sound);

let context = null;

/** To be called in a tap: phones let a page make sounds only after one. */
export function allowBell() {
  try {
    // Music from another app plays on, and a silenced phone stays silent.
    if (navigator.audioSession) navigator.audioSession.type = 'ambient';
    context ??= new Sound();
    context.resume().catch(() => {});
  } catch { /* it stays silent */ }
}

export async function ring() {
  try {
    if (!context) return;
    // The phone may have put it to sleep meanwhile.
    if (context.state !== 'running') await context.resume();
    for (let beep = 0; beep < BEEPS; beep += 1) {
      const start = context.currentTime + beep * EVERY_S;
      const tone = context.createOscillator();
      const volume = context.createGain();
      tone.frequency.value = TONE_HZ;
      // Without the slopes it would crack.
      volume.gain.setValueAtTime(0, start);
      volume.gain.linearRampToValueAtTime(0.5, start + 0.01);
      volume.gain.setValueAtTime(0.5, start + BEEP_S - 0.03);
      volume.gain.linearRampToValueAtTime(0, start + BEEP_S);
      tone.connect(volume).connect(context.destination);
      tone.start(start);
      tone.stop(start + BEEP_S);
    }
  } catch { /* it stays silent */ }
}
