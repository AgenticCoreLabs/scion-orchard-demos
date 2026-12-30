import { checkout } from './checkout.js';

export function postOrder(request) {
  return checkout(request.body.cart);
}
