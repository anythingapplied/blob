import { describe, it, expect } from 'vitest'
import { largestComponent, shapeCells, validatePlacement } from '../src/gameLogic'
import { SHAPES, type Blob } from '../src/types'

const emptyBlob: Blob = { cells: [], bonus: 0 }

describe('shapeCells', () => {
  it('maps die 1 to one cell', () => {
    expect(shapeCells(1, 3, 4)).toEqual([{ x: 3, y: 4 }])
  })
  it('maps die 6 to six cells', () => {
    expect(shapeCells(6, 0, 0)).toEqual(SHAPES[6])
  })
})

describe('validatePlacement', () => {
  it('allows the first placement anywhere', () => {
    expect(validatePlacement(emptyBlob, 1, 5, 5)).toBeNull()
  })
  it('rejects placements outside the grid', () => {
    expect(validatePlacement(emptyBlob, 1, -1, 0)).toBe('Outside the grid')
    expect(validatePlacement(emptyBlob, 1, 20, 0)).toBe('Outside the grid')
  })
  it('rejects overlapping shapes', () => {
    const blob: Blob = { cells: [[{ x: 5, y: 5 }, 1]], bonus: 0 }
    expect(validatePlacement(blob, 1, 5, 5)).toBe('Overlaps the blob')
  })
  it('requires connection after the first placement', () => {
    const blob: Blob = { cells: [[{ x: 5, y: 5 }, 1]], bonus: 0 }
    expect(validatePlacement(blob, 1, 10, 10)).toBe('Must touch the blob')
    expect(validatePlacement(blob, 1, 6, 5)).toBeNull()
  })
})

describe('largestComponent', () => {
  it('counts a connected pair', () => {
    const blob: Blob = {
      cells: [[{ x: 0, y: 0 }, 1], [{ x: 1, y: 0 }, 2]],
      bonus: 0,
    }
    expect(largestComponent(blob)).toBe(2)
  })
  it('separates disconnected cells', () => {
    const blob: Blob = {
      cells: [[{ x: 0, y: 0 }, 1], [{ x: 10, y: 10 }, 2]],
      bonus: 0,
    }
    expect(largestComponent(blob)).toBe(1)
  })
})
