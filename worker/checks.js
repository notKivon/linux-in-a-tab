// What the relay works out about its visitors and what they ask for.

// A request for a package, given its first line and headers. Null if it's not one.
const PASSED_ON = ['if-modified-since', 'if-none-match', 'if-range', 'range'];
export function packageRequest(text) {
  const [first, ...lines] = text.split('\r\n');
  const [, method, path, version] = first.match(/^(GET|HEAD) (\/[!-~]*) HTTP\/1\.([01])$/) ?? [];
  if (!method) return null;
  const headers = { 'accept-encoding': 'identity' };
  let last = version === '0';
  for (const line of lines) {
    const [, name, value] = line.match(/^([\w-]+):[ \t]*([ -~]*)$/) ?? [];
    if (!name) return null;
    if (PASSED_ON.includes(name.toLowerCase())) headers[name.toLowerCase()] = value;
    if (/^connection$/i.test(name) && /close/i.test(value)) last = true;
  }
  return { method, path, headers, last };
}

// One visitor can have a great many IPv6 addresses, which share their first half.
export function visitor(address) {
  if (!address.includes(':')) return address;
  const [start, end] = address.toLowerCase().split('::');
  const parts = start ? start.split(':') : [];
  const rest = end ? end.split(':') : [];
  while (end !== undefined && parts.length + rest.length < 8) parts.push('0');
  return [...parts, ...rest].slice(0, 4).map((part) => part.replace(/^0+(?=.)/, '')).join(':');
}
