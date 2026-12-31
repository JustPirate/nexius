/**
 * SVG Visualization Engine for Sparklines and Real-time Telemetry Charts
 */

export class RollingBuffer {
  constructor(capacity = 30) {
    this.capacity = capacity;
    this.samples = [];
  }

  push(value) {
    this.samples.push(value);
    if (this.samples.length > this.capacity) {
      this.samples.shift();
    }
  }

  getValues() {
    return [...this.samples];
  }
}

/**
 * Generates an SVG path 'd' string for network card sparklines.
 * @param {number[]} values - Array of numeric samples
 * @param {number} [width=240]
 * @param {number} [height=34]
 * @returns {string} SVG path definition
 */
export function generateSparklinePath(values, width = 240, height = 34) {
  if (!values || values.length < 2) {
    return `M 0 ${height / 2} L ${width} ${height / 2}`;
  }

  const sanitized = values.map(v => (Number.isFinite(v) ? v : 0));
  const min = Math.min(...sanitized);
  const max = Math.max(...sanitized);
  const range = max - min || 1;
  const padding = 4;
  const usableHeight = height - padding * 2;

  const step = width / (sanitized.length - 1);
  return sanitized
    .map((v, i) => {
      const safeV = Number.isFinite(v) ? v : 0;
      const x = +(i * step).toFixed(1);
      // Invert Y so lower latency values sit higher on graph
      const y = +(height - padding - ((safeV - min) / range) * usableHeight).toFixed(1);
      const safeY = Number.isFinite(y) ? y : +(height / 2).toFixed(1);
      return `${i === 0 ? 'M' : 'L'} ${x} ${safeY}`;
    })
    .join(' ');
}

/**
 * Renders the live performance line and filled gradient area.
 * @param {SVGElement} svgElement - Target <svg class="chart">
 * @param {number[]} values - Rolling sample array
 * @param {number} [width=420]
 * @param {number} [height=100]
 */
export function updateLivePerformanceChart(svgElement, values, width = 420, height = 100) {
  if (!svgElement) return;
  const lineEl = svgElement.querySelector('.chart-line');
  const areaEl = svgElement.querySelector('.chart-area');

  if (!values || values.length < 2) {
    if (lineEl) lineEl.setAttribute('d', '');
    if (areaEl) areaEl.setAttribute('d', '');
    return;
  }

  const sanitized = values.map(v => (Number.isFinite(v) ? v : 0));
  const min = Math.max(0, Math.min(...sanitized) - 2);
  const max = Math.max(30, Math.max(...sanitized) + 5);
  const range = max - min || 1;
  const step = width / (sanitized.length - 1);

  const points = sanitized.map((v, i) => {
    const safeV = Number.isFinite(v) ? v : 0;
    const x = +(i * step).toFixed(1);
    const y = +(height - ((safeV - min) / range) * (height - 10) - 5).toFixed(1);
    const safeY = Number.isFinite(y) ? y : +(height / 2).toFixed(1);
    return [x, safeY];
  });

  const linePath = points.map((p, i) => `${i === 0 ? 'M' : 'L'} ${p[0]} ${p[1]}`).join(' ');
  const areaPath = `${linePath} L ${width} ${height} L 0 ${height} Z`;

  if (lineEl) lineEl.setAttribute('d', linePath);
  if (areaEl) areaEl.setAttribute('d', areaPath);
}
