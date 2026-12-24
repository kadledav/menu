// The foods a step speaks of, with their amounts for tonight. Which sentence speaks of
// which food is up to the server; here the sentences are looked for in the steps as they
// are shown.

/**
 * For every step what to weigh for it: "mouka 40 g", or "mouka celkem 40 g" when the steps
 * speak of it more than once. A recipe kept in the phone from before has no sentences.
 */
export function amountsOf(steps, { spoken = [], scaled }) {
  return steps.map((step) => {
    const text = step.replace(/\s+/g, ' ');
    const foods = spoken.filter((sentence) => text.includes(sentence.text)).flatMap((sentence) => sentence.foods);
    const once = foods.filter(({ line }, index) => foods.findIndex((other) => other.line === line) === index);
    return once.map(({ line, name, is_total: isTotal }) => ({
      name, amount: `${isTotal ? 'celkem ' : ''}${scaled[line].quantity}`,
    }));
  });
}
