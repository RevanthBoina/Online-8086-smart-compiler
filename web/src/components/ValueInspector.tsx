import { useEffect, useRef, useState, type ReactNode } from 'react';

type Props = { value: number; width: 8 | 16 | 20; label: string; address?: boolean; original?: string; wordValue?: number; children: ReactNode };

/** A deliberately explicit value popover; it never opens a workspace panel. */
export function ValueInspector({ value, width, label, address = false, original, wordValue, children }: Props) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); };
    const key = (event: KeyboardEvent) => { if (event.key === 'Escape') setOpen(false); };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', key);
    return () => { document.removeEventListener('pointerdown', outside); document.removeEventListener('keydown', key); };
  }, [open]);
  const modulus = 2 ** width;
  const unsigned = ((value % modulus) + modulus) % modulus;
  const signed = unsigned >= modulus / 2 ? unsigned - modulus : unsigned;
  const binary = unsigned.toString(2).padStart(width, '0').replace(/(.{4})(?=.)/g, '$1 ');
  const hex = unsigned.toString(16).toUpperCase().padStart(Math.ceil(width / 4), '0');
  const little = Array.from({ length: Math.ceil(width / 8) }, (_, index) => Math.floor(unsigned / (2 ** (8 * index))) % 256).map(byte => byte.toString(16).toUpperCase().padStart(2, '0')).join(' ');
  return <span ref={root} className="value-anchor">
    <button type="button" className="value-trigger" aria-label={`Inspect ${label}`} aria-expanded={open} onClick={() => setOpen(!open)}>{children}</button>
    {open && <span className="value-popover" role="dialog" aria-label={`${label} value`}>
      <strong>{label}</strong><span>Original: {original ?? value}</span><span>Width: {width} bits</span><span>Unsigned: {unsigned}</span>
      {!address && <span>Signed: {signed}</span>}<span>Binary: {binary}</span><span>Hex: {hex}</span><span>Little-endian: {little}</span>
      <button type="button" className="btn tiny" onClick={() => void navigator.clipboard?.writeText(String(unsigned))}>Copy decimal</button>
      {wordValue !== undefined && <ValueInspector value={wordValue} width={16} label={`Little-endian word at ${label}`}>Inspect little-endian word</ValueInspector>}
    </span>}
  </span>;
}
