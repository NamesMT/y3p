import { cpuUsage } from 'node:process'
import { expect, it } from 'vitest'
import { all, readXml, textIn } from './xml'

it('reads a list as S3 gives it', () => {
  const list = readXml(`<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
  <Name>vaults</Name><Prefix/>
  <Contents><Key>a%2Fb</Key><ETag>&quot;12&#x61;&#98;&quot;</ETag><Owner><ID>1</ID></Owner></Contents>
  <Contents><Key>c &amp; d &lt;&gt;&apos;</Key></Contents>
</ListBucketResult>
`)
  expect(list.name).toBe('ListBucketResult')
  expect(textIn(list, 'Name')).toBe('vaults')
  expect(textIn(list, 'Prefix')).toBe('')
  expect(textIn(list, 'IsTruncated')).toBe(null)
  const [first, second] = all(list, 'Contents')
  expect(textIn(first!, 'ETag')).toBe('"12ab"')
  expect(textIn(second!, 'Key')).toBe('c & d <>\'')
})

it('refuses everything else', () => {
  for (const text of [
    '',
    'words',
    '<a>',
    '<a></b>',
    '</a>',
    '<a/><b/>',
    '<a/>words',
    'words<a/>',
    '<a><b></a></b>',
    '<a',
    '<a>&copy;</a>',
    '<a>&toString;</a>',
    '<a>a & b</a>',
    '<a>&#0;</a>',
    '<a>&#xD800;</a>',
    '<a>&#x110000;</a>',
    '<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>',
    '<!DOCTYPE a><a/>',
    '<a><!-- b --></a>',
    '<a><![CDATA[b]]></a>',
    '<a><?b c?></a>',
    '<a/><?xml version="1.0"?>',
    '<?xml version="1.0"?><?xml version="1.0"?><a/>',
    '<a b=c></a>',
    '<a b="<"></a>',
    '<a>'.repeat(20) + '</a>'.repeat(20),
    '{"a":1}',
  ])
    expect(() => readXml(text), text).toThrow('notStorage')
  expect(() => textIn(readXml('<a><b>1</b><b>2</b></a>'), 'b')).toThrow('notStorage')
  expect(() => textIn(readXml('<a><b><c/></b></a>'), 'b')).toThrow('notStorage')
})

it('takes no long time for a hostile answer', () => {
  // Not the clock: the computer can be busy with other tests.
  const start = cpuUsage()
  for (const text of [
    `<a>${'<b>'.repeat(300_000)}`,
    `<a ${'b="c" '.repeat(150_000)}`,
    `<a ${' '.repeat(1_000_000)}`,
    `<a>${'&'.repeat(1_000_000)}</a>`,
    `<a>${'&#'.repeat(500_000)}</a>`,
    `<${'a'.repeat(1_000_000)}`,
    `</${' '.repeat(1_000_000)}`,
  ])
    expect(() => readXml(text), text.slice(0, 20)).toThrow('notStorage')
  readXml(`<a>${'<b/>c&amp;'.repeat(100_000)}</a>`)
  expect(cpuUsage(start).user / 1000).toBeLessThan(4000)
}, 60_000)
