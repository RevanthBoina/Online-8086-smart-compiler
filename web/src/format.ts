/** Number formatting helpers shared by every panel. */

export function hex(value: number, digits = 4): string {
  return value.toString(16).toUpperCase().padStart(digits, '0');
}

export function hexByte(value: number): string {
  return hex(value, 2);
}

export function hexAddress(value: number, digits = 5): string {
  return hex(value, digits);
}

export function decimal(value: number): string {
  return value.toString(10);
}

export function signedDecimal(value: number, bits = 16): string {
  const limit = 1 << (bits - 1);
  return (value >= limit ? value - (limit << 1) : value).toString(10);
}

/** Formats a register value for the register panel. */
export function registerValue(value: number): { hex: string; dec: string } {
  return { hex: hex(value), dec: decimal(value) };
}

export function bytesToAscii(bytes: number[]): string {
  return bytes.map(byte => (byte >= 0x20 && byte <= 0x7e ? String.fromCharCode(byte) : '.')).join('');
}

/** Case-insensitive equality used when matching mnemonics in the UI. */
export function sameText(left: string, right: string): boolean {
  return left.toUpperCase() === right.toUpperCase();
}
