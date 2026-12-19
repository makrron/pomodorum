export type TimelineZoomId = "compact" | "normal" | "expanded" | "detail";

export interface TimelineZoomPreset {
  id: TimelineZoomId;
  hourHeight: number;
  label: string;
}

export const TIMELINE_ZOOM_PRESETS: readonly TimelineZoomPreset[] = [
  { id: "compact", hourHeight: 56, label: "0.7×" },
  { id: "normal", hourHeight: 84, label: "1×" },
  { id: "expanded", hourHeight: 128, label: "1.5×" },
  { id: "detail", hourHeight: 180, label: "2×" },
] as const;

export const MIN_BLOCK_HEIGHT_PX = 24;
export const BLOCK_GAP_PX = 2;
export const MAX_NUDGE_PX = 26;

export type BlockDensity = "compact" | "standard" | "detailed";

export interface TimelineTrackInput<T> {
  id: string;
  startMinsFromMidnight: number;
  durationMins: number;
  minHeightPx?: number;
  data: T;
}

export interface TimelineTrackLayout<T> {
  id: string;
  data: T;
  rawTopPx: number;
  topPx: number;
  heightPx: number;
  colIndex: number;
  colCount: number;
  density: BlockDensity;
  isNudged: boolean;
}

export function getBlockDensity(heightPx: number): BlockDensity {
  if (heightPx < 42) return "compact";
  if (heightPx < 66) return "standard";
  return "detailed";
}

function intervalsOverlap(
  aTop: number,
  aBottom: number,
  bTop: number,
  bBottom: number,
): boolean {
  return aTop < bBottom && bTop < aBottom;
}

interface PlacedCandidate<T> {
  id: string;
  data: T;
  rawTopPx: number;
  rawBottomPx: number;
  topPx: number;
  heightPx: number;
  colIndex: number;
  density: BlockDensity;
  isNudged: boolean;
}

/**
 * Distribuye bloques en un carril vertical evitando cualquier solapamiento visual.
 *
 * Usa empaquetado híbrido:
 * 1. Si no colisiona en una columna existente, se coloca en su hora exacta.
 * 2. Si colisiona solo visualmente (por altura mínima) o <= 2 min y el ajuste
 *    vertical es <= MAX_NUDGE_PX, aplica un suave desplazamiento vertical para
 *    conservar el ancho completo.
 * 3. Si el desplazamiento sería excesivo o hay solapamiento real prolongado,
 *    abre una columna lateral y reparte el ancho por componente conexo.
 */
export function layoutTimelineTrack<T>(
  items: readonly TimelineTrackInput<T>[],
  hourHeight: number,
  options?: {
    minHeightPx?: number;
    blockGapPx?: number;
    maxNudgePx?: number;
  },
): TimelineTrackLayout<T>[] {
  if (items.length === 0) return [];

  const defaultMinHeight = options?.minHeightPx ?? MIN_BLOCK_HEIGHT_PX;
  const gapPx = options?.blockGapPx ?? BLOCK_GAP_PX;
  const maxNudgePx = options?.maxNudgePx ?? MAX_NUDGE_PX;
  const realOverlapTolerancePx = (2 / 60) * hourHeight;

  const normalized = items
    .map((item) => {
      const clampedStart = Math.max(0, item.startMinsFromMidnight);
      const safeDur = Math.max(0, item.durationMins);
      const rawTopPx = (clampedStart / 60) * hourHeight;
      const naturalHeightPx = (safeDur / 60) * hourHeight;
      const minH = item.minHeightPx ?? defaultMinHeight;
      const heightPx = Math.max(minH, naturalHeightPx);
      return {
        id: item.id,
        data: item.data,
        rawTopPx,
        rawBottomPx: rawTopPx + naturalHeightPx,
        heightPx,
      };
    })
    .sort((a, b) => {
      if (a.rawTopPx !== b.rawTopPx) return a.rawTopPx - b.rawTopPx;
      return b.heightPx - a.heightPx;
    });

  // Cada columna guarda el `bottom` visual del último bloque colocado en ella
  // y su `rawBottomPx` para distinguir solapamiento real de solapamiento por minHeight.
  const columns: { visualBottom: number; rawBottom: number }[] = [];
  const placed: PlacedCandidate<T>[] = [];

  for (const item of normalized) {
    let chosenCol = -1;
    let chosenTop = item.rawTopPx;
    let isNudged = false;

    // 1. Buscar la primera columna donde quepa exactamente en su rawTopPx
    for (let c = 0; c < columns.length; c += 1) {
      if (item.rawTopPx >= columns[c].visualBottom + gapPx) {
        chosenCol = c;
        chosenTop = item.rawTopPx;
        break;
      }
    }

    // 2. Si no cabe sin tocar, intentar nudge vertical suave en la columna con menor drift
    if (chosenCol === -1) {
      let bestCol = -1;
      let bestDrift = Infinity;
      for (let c = 0; c < columns.length; c += 1) {
        const candidateTop = columns[c].visualBottom + gapPx;
        const drift = candidateTop - item.rawTopPx;
        const realOverlap = columns[c].rawBottom - item.rawTopPx;
        if (
          drift > 0 &&
          drift <= maxNudgePx &&
          realOverlap <= realOverlapTolerancePx &&
          drift < bestDrift
        ) {
          bestDrift = drift;
          bestCol = c;
        }
      }
      if (bestCol !== -1) {
        chosenCol = bestCol;
        chosenTop = columns[bestCol].visualBottom + gapPx;
        isNudged = true;
      }
    }

    // 3. Si tampoco es viable hacer nudge, abrir nueva columna lateral
    if (chosenCol === -1) {
      chosenCol = columns.length;
      chosenTop = item.rawTopPx;
      columns.push({
        visualBottom: chosenTop + item.heightPx,
        rawBottom: item.rawBottomPx,
      });
    } else {
      columns[chosenCol].visualBottom = chosenTop + item.heightPx;
      columns[chosenCol].rawBottom = Math.max(
        columns[chosenCol].rawBottom,
        item.rawBottomPx,
      );
    }

    placed.push({
      id: item.id,
      data: item.data,
      rawTopPx: item.rawTopPx,
      rawBottomPx: item.rawBottomPx,
      topPx: chosenTop,
      heightPx: item.heightPx,
      colIndex: chosenCol,
      density: getBlockDensity(item.heightPx),
      isNudged,
    });
  }

  // Calcular colCount por componente conexo de intervalos visuales [topPx, topPx + heightPx]
  const n = placed.length;
  const visited = new Array<boolean>(n).fill(false);
  const colCounts = new Array<number>(n).fill(1);

  for (let i = 0; i < n; i += 1) {
    if (visited[i]) continue;
    const queue = [i];
    const component: number[] = [];
    visited[i] = true;

    while (queue.length > 0) {
      const curr = queue.shift() as number;
      component.push(curr);
      const aTop = placed[curr].topPx;
      const aBottom = aTop + placed[curr].heightPx;

      for (let j = 0; j < n; j += 1) {
        if (visited[j]) continue;
        const bTop = placed[j].topPx;
        const bBottom = bTop + placed[j].heightPx;
        if (intervalsOverlap(aTop, aBottom, bTop, bBottom)) {
          visited[j] = true;
          queue.push(j);
        }
      }
    }

    let maxCol = 0;
    for (const idx of component) {
      if (placed[idx].colIndex > maxCol) maxCol = placed[idx].colIndex;
    }
    const count = maxCol + 1;
    for (const idx of component) {
      colCounts[idx] = count;
    }
  }

  return placed.map((item, idx) => ({
    id: item.id,
    data: item.data,
    rawTopPx: item.rawTopPx,
    topPx: item.topPx,
    heightPx: item.heightPx,
    colIndex: item.colIndex,
    colCount: colCounts[idx],
    density: item.density,
    isNudged: item.isNudged,
  }));
}

export interface DualLaneLayout<L, R> {
  left: (TimelineTrackLayout<L> & { fullWidth: boolean })[];
  right: (TimelineTrackLayout<R> & { fullWidth: boolean })[];
}

/**
 * Determina para cada bloque si debe ocupar el 100% del ancho o compartir
 * carril (49% / 49%) cuando realmente coexiste con algún bloque del carril opuesto.
 */
export function assignDualLaneWidths<L, R>(
  leftBlocks: readonly TimelineTrackLayout<L>[],
  rightBlocks: readonly TimelineTrackLayout<R>[],
): DualLaneLayout<L, R> {
  const left = leftBlocks.map((lb) => {
    const lBottom = lb.topPx + lb.heightPx;
    const overlapsRight = rightBlocks.some((rb) =>
      intervalsOverlap(lb.topPx, lBottom, rb.topPx, rb.topPx + rb.heightPx),
    );
    return { ...lb, fullWidth: !overlapsRight };
  });

  const right = rightBlocks.map((rb) => {
    const rBottom = rb.topPx + rb.heightPx;
    const overlapsLeft = leftBlocks.some((lb) =>
      intervalsOverlap(rb.topPx, rBottom, lb.topPx, lb.topPx + lb.heightPx),
    );
    return { ...rb, fullWidth: !overlapsLeft };
  });

  return { left, right };
}
