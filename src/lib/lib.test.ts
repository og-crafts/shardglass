import { expect, test } from 'vitest'
import { csv, flat, parse, pretty, show } from './json'
import { curl, idx, requestAt, requests } from './console'
test('big numbers keep every digit', () => { const v = parse('{"id":9007199254740993,"p":1.10}'); expect(pretty(v)).toContain('9007199254740993'); expect(pretty(v)).toContain('1.10'); expect(show(v.id)).toBe('9007199254740993') })
test('nested objects become columns', () => { expect(Object.keys(flat(parse('{"a":{"b":1,"c":[1]},"d":null}')))).toEqual(['a.b', 'a.c', 'd']) })
test('csv quotes and defuses formulas in text', () => { expect(csv(['a', 'n'], [{ a: '=cmd()', n: parse('-5') }, { a: 'x,"y"', n: null }])).toBe('a,n\r\n\'=cmd(),-5\r\n"x,""y""",') })
test('console splits requests', () => {
  const t = '# note\nGET _search\n{\n "a": 1\n}\n\npost /x/_doc\n{"s": """GET /fake\n"q" """}\nDELETE /y'
  const r = requests(t); expect(r.map((x) => `${x.method} ${x.path}`)).toEqual(['GET /_search', 'POST /x/_doc', 'DELETE /y'])
  expect(JSON.parse(r[1].body).s).toBe('GET /fake\n"q" '); expect(requestAt(t, t.indexOf('"a"'))!.path).toBe('/_search'); expect(requestAt(t, 2)).toBeNull()
})
test('curl quotes for the shell', () => { expect(curl('http://h', { method: 'POST', path: '/a/_search', body: `{"q":"it's"}` })).toContain(`it'\\''s`) })
test('index names are encoded, patterns kept', () => { expect(idx('logs-*, a/b')).toBe('logs-*,a%2Fb') })
