import { describe, it, expect } from 'vitest'
import { canGrowDef, canPlaceCity, defShapeForDie, largestDefComponent, legendShape, normalize, translate } from '../src/gameLogic'
import type { GameState, Point } from '../src/types'

function makeState(): GameState {
  // Minimal state resembling server output for tests.
  return {
    rules_version: 2,
    round: 0,
    rolls: [],
    phase: 'placing_city',
    current_roll: { die_a: 1, die_b: 2 },
    place_die: 1,
    grow_die: 2,
    defs: {
      width: 21,
      height: 14,
      cells: [
        [{ x: 3, y: 2 }, 1], [{ x: 2, y: 3 }, 1], [{ x: 3, y: 3 }, 1], [{ x: 4, y: 3 }, 1],
        [{ x: 9, y: 2 }, 2], [{ x: 10, y: 2 }, 2], [{ x: 10, y: 3 }, 2], [{ x: 11, y: 3 }, 2],
      ],
    },
    city: { width: 24, height: 24, buildings: [], splats: [] },
    blob: [],
    claimed_splats: [],
    pending_bonus: 0,
    round_log: [],
    finished: false,
    score: 0,
  }
}

describe('legendShape', () => {
  it('returns the fixed shapes', () => {
    expect(legendShape(1)).toEqual([{x:0,y:0},{x:1,y:0}])
    expect(legendShape(2)).toEqual([{x:0,y:0},{x:0,y:1}])
    expect(legendShape(3)).toHaveLength(3)
  })
})

describe('normalize/translate', () => {
  it('normalizes to origin', () => {
    expect(normalize([{x:5,y:5},{x:6,y:5}])).toEqual([{x:0,y:0},{x:1,y:0}])
  })
  it('translates', () => {
    expect(translate([{x:0,y:0},{x:1,y:0}], 3, 4)).toEqual([{x:3,y:4},{x:4,y:4}])
  })
})

describe('defShapeForDie', () => {
  it('returns the connected component for a die', () => {
    const g = makeState()
    const shape = defShapeForDie(g.defs, 1)
    expect(shape).toHaveLength(4)
    expect(shape).toContainEqual({x:3,y:2})
  })
})

describe('canPlaceCity', () => {
  it('allows first placement anywhere legal', () => {
    const g = makeState()
    expect(canPlaceCity(g, [{x:0,y:0},{x:1,y:0}])).toBeNull()
  })
  it('rejects out of bounds', () => {
    const g = makeState()
    expect(canPlaceCity(g, [{x:-1,y:0}])).toBe('Outside the city')
  })
  it('requires connection after first placement', () => {
    const g = makeState()
    g.blob = [{x:5,y:5}]
    expect(canPlaceCity(g, [{x:10,y:10}])).toBe('Must connect orthogonally to your existing blob')
    expect(canPlaceCity(g, [{x:6,y:5}])).toBeNull()
  })
  it('rejects overlap', () => {
    const g = makeState()
    g.blob = [{x:5,y:5}]
    expect(canPlaceCity(g, [{x:5,y:5}])).toBe('Overlaps an existing blob square')
  })
})

describe('canGrowDef', () => {
  it('allows adjacent growth', () => {
    const g = makeState()
    // place die 2's legend (vertical 2) adjacent to die 1's def shape
    // die 1 shape includes (2,3),(3,3),(4,3),(3,2). Adjacent below (2,3) is (2,4)
    const err = canGrowDef(g, 1, [{x:2,y:4},{x:2,y:5}])
    expect(err).toBeNull()
  })
  it('rejects non-adjacent growth', () => {
    const g = makeState()
    const err = canGrowDef(g, 1, [{x:0,y:0},{x:0,y:1}])
    expect(err).toBe('Growth must touch the definition orthogonally')
  })
})

describe('largestDefComponent', () => {
  it('returns size of largest component', () => {
    const g = makeState()
    expect(largestDefComponent(g.defs)).toBe(4)
  })
})
