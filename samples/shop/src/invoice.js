import { totalPrice } from './prices.js';

export function invoiceText(order) {
  return `To pay: ${totalPrice(order.items)}`;
}
