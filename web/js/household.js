// What this browser keeps of the household, to be forgotten with a logout.

import { dropAsked } from './asked.js';
import { dropDishes } from './cooking.js';
import { dropEvening } from './evening.js';
import { forgetPlaces } from './place.js';
import { shop } from './shop.js';
import { dropWalk } from './walk.js';

/** In the tab where somebody logged out, and in every other one that hears of it. */
export function forgetHousehold() {
  dropWalk();
  dropDishes();
  dropEvening();
  dropAsked();
  forgetPlaces();
}

/** Somebody logged out here. The other tabs hear of it from the shopping. */
export function logOutHere() {
  forgetHousehold();
  shop.forget();
}
