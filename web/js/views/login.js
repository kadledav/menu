import { ApiError, post } from '../api.js';
import { h } from '../dom.js';

export function login(done) {
  const error = h('p', { class: 'error', role: 'alert' });
  const password = h('input', {
    type: 'password', id: 'password', name: 'password', required: true, autocomplete: 'current-password',
  });
  const submit = async (event) => {
    event.preventDefault();
    error.textContent = '';
    try {
      await post('/login', { password: password.value });
      done();
    } catch (problem) {
      if (!(problem instanceof ApiError)) throw problem;
      error.textContent = problem.message;
      password.select();
    }
  };
  return h('section', { class: 'login' },
    h('form', { class: 'plate', onsubmit: submit },
      h('h1', {}, 'Co k večeři?'),
      h('label', { for: 'password' }, 'Heslo domácnosti'),
      password,
      error,
      h('button', { class: 'primary' }, 'Vstoupit')));
}
