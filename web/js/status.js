// The one line under the field of the shopping list: how much is left, and what
// is wrong. What waits for the server is no task for whoever shops: it is safe in
// the phone and goes by itself.

const PROBLEMS = {
  offline: 'bez spojení', login: 'potřebuje heslo', version: 'čeká nová verze', trouble: 'server má potíže',
};

/** `isTonight` when the list shows only what is for tonight. */
export function statusText({ left, bought }, { problem, isSlow, waiting, isSafe }, isTonight = false) {
  const wrong = PROBLEMS[problem];
  // All of it has to fit on one line of a phone.
  const all = isTonight ? 'Na dnešek vše' : wrong ? 'Vše v\u00a0košíku' : 'Všechno je v\u00a0košíku';
  const progress = left ? `${isTonight ? 'Na dnešek' : 'Zbývá'} ${left}` : bought || isTonight ? all : 'Nic nechybí';
  const kept = waiting > 0 && (isSafe ? 'uloženo v\u00a0telefonu' : 'nezavírejte aplikaci');
  return [progress, ...(wrong ? [wrong, kept] : [isSlow && 'odesílám…'])].filter(Boolean).join(' · ');
}
