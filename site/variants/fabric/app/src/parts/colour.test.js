// Run with: node --test src
import assert from 'node:assert/strict'
import test from 'node:test'
import { BIRDS } from '../../../../_shared/birds.js'
import { contrast, mix, wordsOn } from './colour.js'

test('words on the colour of every bird read at 4.5 to 1 or better', () => {
  for (const [id, { colors }] of Object.entries(BIRDS)) {
    assert.ok(contrast(wordsOn(colors.head), colors.head) >= 4.5, `${id}: ${contrast(wordsOn(colors.head), colors.head).toFixed(2)}`)
  }
})

test('mix goes from the first colour to the second', () => {
  assert.equal(mix('#000000', '#ffffff', 0), '#000000')
  assert.equal(mix('#000000', '#ffffff', 1), '#ffffff')
  assert.equal(mix('#102030', '#304050', 0.5), '#203040')
})
