import { ApiError, post } from '../api.js';
import { h } from '../dom.js';
import { shop } from '../shop.js';

/** The screen for a phone that is not logged in. */
export const login = (done) => h('section', { class: 'login' },
  form({ class: 'plate' }, h('h1', {}, 'Co k večeři?'), done));

/** For a sheet over a screen with something in it that is not saved yet. */
export const loginAgain = (done) => form({},
  h('p', {}, 'Přihlášení mezitím vypršelo. Co máte rozepsané, zůstalo na místě. Po zadání hesla to uložte znovu.'), done);

function form(attrs, intro, done) {
  const error = h('p', { class: 'error', role: 'alert' });
  const password = h('input', {
    type: 'password', id: 'password', name: 'password', required: true, autocomplete: 'current-password',
  });
  const submit = async (event) => {
    event.preventDefault();
    error.textContent = '';
    try {
      await post('/login', { password: password.value });
      shop.begin();
      done();
    } catch (problem) {
      if (!(problem instanceof ApiError)) throw problem;
      error.textContent = problem.message;
      password.select();
    }
  };
  return h('form', { ...attrs, onsubmit: submit },
    intro,
    h('label', { for: 'password' }, 'Heslo domácnosti'),
    password,
    error,
    h('button', { class: 'primary' }, 'Vstoupit'));
}
