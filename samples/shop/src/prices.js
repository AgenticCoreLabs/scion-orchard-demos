export function withTax(price) {
  return price * 1.2;
}

export function totalPrice(items) {
  return items.reduce((sum, item) => sum + withTax(item.price), 0);
}
