import { totalPrice } from './prices.js';

export function checkout(cart) {
  return { items: cart.items, total: totalPrice(cart.items) };
}
