import fragment from './core.frag?raw';

// One full-screen triangle. No geometry uploads, post-processing or scene graph.
const vertex = `#version 300 es
void main() {
  vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`;

export function createField(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext('webgl2', {
    antialias: false, alpha: false, depth: false, powerPreference: 'low-power'
  });
  const program = gl?.createProgram();
  if (!gl || !program) return;
  for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
    const shader = gl.createShader(type);
    if (shader) {
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      gl.deleteShader(shader);
    }
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.warn('Using static core artwork', gl.getProgramInfoLog(program));
    gl.deleteProgram(program);
    return;
  }
  gl.useProgram(program);
  const uniform = (key: string) => gl.getUniformLocation(program, key);
  const time = uniform('uTime'), mouse = uniform('uMouse'), pulse = uniform('uPulse');
  const resolution = uniform('uResolution'), quality = uniform('uQuality');
  let scale = 1;
  function resize() {
    const width = Math.max(1, canvas.clientWidth);
    const pixels = Math.min(1100, width * window.devicePixelRatio) * scale;
    canvas.width = Math.round(pixels);
    canvas.height = Math.round(pixels / 2.4);
    gl!.viewport(0, 0, canvas.width, canvas.height);
    gl!.uniform2f(resolution, canvas.width, canvas.height);
    gl!.uniform1f(quality, scale);
  }
  resize();
  return {
    resize,
    // Limit the cost of the ray marcher on integrated GPUs and software renderers.
    easeLoad() {
      if (scale <= .55) return;
      scale = Math.max(.55, scale - .15);
      resize();
    },
    draw(seconds: number, x: number, y: number, impulse: number) {
      gl.uniform1f(time, seconds);
      gl.uniform2f(mouse, x, y);
      gl.uniform1f(pulse, impulse);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    destroy() { gl.deleteProgram(program); }
  };
}

