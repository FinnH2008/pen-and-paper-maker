// Unveränderlicher Zustand + Patches. Ein Patch ist eine Liste aus [pfad, wert] (setzen) oder [pfad] (löschen).
import { isObj } from './util.js';

const BAD = new Set(['__proto__', 'prototype', 'constructor']);
export const safePath = (path) => Array.isArray(path) && path.length > 0 && path.length < 16 &&
  path.every((k) => (typeof k === 'string' || Number.isInteger(k)) && !BAD.has(k));

export function getIn(o, path) {
  for (const k of path) {
    if (o == null || !Object.hasOwn(o, k)) return undefined;
    o = o[k];
  }
  return o;
}

export function setIn(o, path, v) {
  if (!path.length) return v;
  const [k, ...rest] = path;
  if (BAD.has(k)) return o;
  const next = setIn(o == null ? undefined : o[k], rest, v);
  if (o != null && o[k] === next && Object.hasOwn(o, k)) return o;
  if (Array.isArray(o)) { const c = o.slice(); c[k] = next; return c; }
  return { ...(o || {}), [k]: next };
}

export function delIn(o, path) {
  const [k, ...rest] = path;
  if (o == null || !Object.hasOwn(o, k)) return o;
  if (rest.length) return setIn(o, [k], delIn(o[k], rest));
  if (Array.isArray(o)) return o.filter((_, i) => i !== +k);
  const { [k]: _gone, ...left } = o;
  return left;
}

export function diff(a, b, path = [], out = []) {
  if (a === b) return out;
  if (isObj(a) && isObj(b)) {
    for (const k in a) if (b[k] === undefined && a[k] !== undefined) out.push([[...path, k]]);
    for (const k in b) if (b[k] !== undefined) diff(a[k], b[k], [...path, k], out);
  } else if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) {
    for (let i = 0; i < a.length; i++) diff(a[i], b[i], [...path, i], out);
  } else out.push([path, b === undefined ? null : b]);
  return out;
}

export function applyPatch(o, patch) {
  for (const p of patch) o = p.length > 1 ? setIn(o, p[0], p[1]) : delIn(o, p[0]);
  return o;
}
