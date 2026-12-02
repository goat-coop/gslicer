const MESH_VERT_SRC = `
attribute vec3 a_pos;
attribute vec3 a_normal;
uniform mat4 u_mvp;
varying vec3 v_normal;

void main() {
    v_normal = a_normal;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
`;

const MESH_FRAG_SRC = `
precision mediump float;
varying vec3 v_normal;
uniform vec3 u_color;
uniform float u_alpha;

void main() {
    float nlen = length(v_normal);
    vec3 n = nlen > 0.0001 ? (v_normal / nlen) : vec3(0.0, 0.0, 1.0);
    vec3 l1 = normalize(vec3(0.45, -0.55, 0.70));
    vec3 l2 = normalize(vec3(-0.40, 0.55, 0.35));
    float d1 = max(dot(n, l1), 0.0);
    float d2 = max(dot(n, l2), 0.0) * 0.45;
    float back = max(dot(-n, l1), 0.0) * 0.20;
    float shade = clamp(0.26 + d1 * 0.68 + d2 + back, 0.0, 1.0);
    gl_FragColor = vec4(u_color * shade, u_alpha);
}
`;

const LINE_VERT_SRC = `
attribute vec3 a_pos;
attribute vec3 a_color;
uniform mat4 u_mvp;
varying vec3 v_color;

void main() {
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
`;

const LINE_FRAG_SRC = `
precision mediump float;
varying vec3 v_color;
uniform float u_alpha;

void main() {
    gl_FragColor = vec4(v_color, u_alpha);
}
`;

function clamp(v, lo, hi) {
    return Math.max(lo, Math.min(hi, v));
}

function sub3(a, b) {
    return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function add3(a, b) {
    return [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
}

function scale3(a, s) {
    return [a[0] * s, a[1] * s, a[2] * s];
}

function dot3(a, b) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function cross3(a, b) {
    return [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
}

function normalize3(a) {
    const len = Math.hypot(a[0], a[1], a[2]);
    if (len <= 1e-12) return [0, 0, 0];
    return [a[0] / len, a[1] / len, a[2] / len];
}

function mulMat4(a, b) {
    const out = new Float32Array(16);
    for (let col = 0; col < 4; col++) {
        const b0 = b[col * 4];
        const b1 = b[col * 4 + 1];
        const b2 = b[col * 4 + 2];
        const b3 = b[col * 4 + 3];
        out[col * 4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3;
        out[col * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3;
        out[col * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
        out[col * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
    }
    return out;
}

function perspectiveMat4(fovDeg, aspect, near, far) {
    const f = 1.0 / Math.tan((fovDeg * Math.PI) / 360.0);
    const nf = 1.0 / (near - far);
    const out = new Float32Array(16);
    out[0] = f / Math.max(aspect, 1e-6);
    out[5] = f;
    out[10] = (far + near) * nf;
    out[11] = -1.0;
    out[14] = 2.0 * far * near * nf;
    return out;
}

function compileShader(gl, type, source) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        const log = gl.getShaderInfoLog(shader) || "Shader compile failed";
        gl.deleteShader(shader);
        throw new Error(log);
    }
    return shader;
}

function createProgram(gl, vertSrc, fragSrc) {
    const vs = compileShader(gl, gl.VERTEX_SHADER, vertSrc);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, fragSrc);
    const prog = gl.createProgram();
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        const log = gl.getProgramInfoLog(prog) || "Program link failed";
        gl.deleteProgram(prog);
        throw new Error(log);
    }
    return prog;
}

function pushLine(arr, x1, y1, z1, x2, y2, z2, r, g, b) {
    arr.push(x1, y1, z1, r, g, b, x2, y2, z2, r, g, b);
}

/**
 * Interactive WebGL2/WebGL1 Z-up 3D viewport for print bed, STL mesh, and sliced toolpaths.
 */
export class Viewport3D {
    /**
     * @param {HTMLCanvasElement} canvas
     */
    constructor(canvas) {
        this.canvas = canvas;
        const gl =
            canvas.getContext("webgl2", { antialias: true, alpha: false }) ||
            canvas.getContext("webgl", { antialias: true, alpha: false });
        if (!gl) {
            throw new Error("WebGL is not supported by this browser.");
        }
        this.gl = gl;

        this.bedWidth = 150;
        this.bedDepth = 150;
        this.bedHeight = 150;
        this.originMode = "corner";

        this.camera = {
            target: [75, 75, 0],
            yaw: -Math.PI / 4,
            pitch: 0.61,
            distance: 270,
            fovDeg: 45,
            near: 0.5,
            far: 3000,
        };

        this.showMesh = true;
        this.meshVertexCount = 0;
        this.toolpathVertexCount = 0;
        this.bedVertexCount = 0;
        this.bedPlateVertexCount = 0;

        this._rafId = 0;
        this._dragMode = null;
        this._activePointerId = null;
        this._lastX = 0;
        this._lastY = 0;

        this._initGl();
        this.resetCamera();
        this._rebuildBedGeometry();
        this._bindEvents();
        this._syncCanvasSize();
        this.requestRender();
    }

    _initGl() {
        const gl = this.gl;

        this.meshProg = createProgram(gl, MESH_VERT_SRC, MESH_FRAG_SRC);
        this.meshLoc = {
            aPos: gl.getAttribLocation(this.meshProg, "a_pos"),
            aNormal: gl.getAttribLocation(this.meshProg, "a_normal"),
            uMvp: gl.getUniformLocation(this.meshProg, "u_mvp"),
            uColor: gl.getUniformLocation(this.meshProg, "u_color"),
            uAlpha: gl.getUniformLocation(this.meshProg, "u_alpha"),
        };

        this.lineProg = createProgram(gl, LINE_VERT_SRC, LINE_FRAG_SRC);
        this.lineLoc = {
            aPos: gl.getAttribLocation(this.lineProg, "a_pos"),
            aColor: gl.getAttribLocation(this.lineProg, "a_color"),
            uMvp: gl.getUniformLocation(this.lineProg, "u_mvp"),
            uAlpha: gl.getUniformLocation(this.lineProg, "u_alpha"),
        };

        this.bedBuffer = gl.createBuffer();
        this.bedPlateBuffer = gl.createBuffer();
        this.meshBuffer = gl.createBuffer();
        this.toolpathBuffer = gl.createBuffer();

        gl.enable(gl.DEPTH_TEST);
        gl.depthFunc(gl.LEQUAL);
        gl.clearColor(0.067, 0.082, 0.114, 1.0);
    }

    _bindEvents() {
        const canvas = this.canvas;

        this._onPointerDown = (e) => {
            if (this._activePointerId !== null) return;
            this._activePointerId = e.pointerId;
            canvas.setPointerCapture(e.pointerId);
            this._lastX = e.clientX;
            this._lastY = e.clientY;
            if (e.button === 2 || e.button === 1 || (e.button === 0 && e.shiftKey)) {
                this._dragMode = "pan";
            } else if (e.button === 0) {
                this._dragMode = "orbit";
            }
        };

        this._onPointerMove = (e) => {
            if (e.pointerId !== this._activePointerId || !this._dragMode) return;
            const dx = e.clientX - this._lastX;
            const dy = e.clientY - this._lastY;
            this._lastX = e.clientX;
            this._lastY = e.clientY;
            if (this._dragMode === "orbit") {
                this.camera.yaw -= dx * 0.008;
                this.camera.pitch = clamp(this.camera.pitch + dy * 0.008, -1.50, 1.50);
            } else if (this._dragMode === "pan") {
                this._panCamera(dx, dy);
            }
            this.requestRender();
        };

        this._onPointerUp = (e) => {
            if (e.pointerId !== this._activePointerId) return;
            if (canvas.hasPointerCapture(e.pointerId)) {
                canvas.releasePointerCapture(e.pointerId);
            }
            this._activePointerId = null;
            this._dragMode = null;
        };

        this._onContextMenu = (e) => {
            e.preventDefault();
        };

        this._onWheel = (e) => {
            e.preventDefault();
            const step = clamp(e.deltaY / 100, -5, 5);
            const factor = Math.pow(1.1, step);
            this.camera.distance = clamp(this.camera.distance * factor, 10, 2000);
            this.requestRender();
        };

        canvas.addEventListener("pointerdown", this._onPointerDown);
        canvas.addEventListener("pointermove", this._onPointerMove);
        canvas.addEventListener("pointerup", this._onPointerUp);
        canvas.addEventListener("pointercancel", this._onPointerUp);
        canvas.addEventListener("contextmenu", this._onContextMenu);
        canvas.addEventListener("wheel", this._onWheel, { passive: false });

        if (typeof ResizeObserver !== "undefined") {
            this._resizeObserver = new ResizeObserver(() => {
                this._syncCanvasSize();
                this.requestRender();
            });
            this._resizeObserver.observe(canvas);
        }
    }

    destroy() {
        if (this._rafId) {
            cancelAnimationFrame(this._rafId);
            this._rafId = 0;
        }
        const canvas = this.canvas;
        canvas.removeEventListener("pointerdown", this._onPointerDown);
        canvas.removeEventListener("pointermove", this._onPointerMove);
        canvas.removeEventListener("pointerup", this._onPointerUp);
        canvas.removeEventListener("pointercancel", this._onPointerUp);
        canvas.removeEventListener("contextmenu", this._onContextMenu);
        canvas.removeEventListener("wheel", this._onWheel);
        if (this._resizeObserver) {
            this._resizeObserver.disconnect();
            this._resizeObserver = null;
        }
    }

    _syncCanvasSize() {
        const dpr = Math.min(window.devicePixelRatio || 1, 2);
        const rect = this.canvas.getBoundingClientRect();
        const width = Math.max(1, Math.floor(rect.width * dpr));
        const height = Math.max(1, Math.floor(rect.height * dpr));
        if (this.canvas.width !== width || this.canvas.height !== height) {
            this.canvas.width = width;
            this.canvas.height = height;
        }
        this.gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    }

    _eyePosition() {
        const cp = Math.cos(this.camera.pitch);
        const offset = [
            this.camera.distance * cp * Math.cos(this.camera.yaw),
            this.camera.distance * cp * Math.sin(this.camera.yaw),
            this.camera.distance * Math.sin(this.camera.pitch),
        ];
        return add3(this.camera.target, offset);
    }

    _panCamera(dx, dy) {
        const eye = this._eyePosition();
        const forward = normalize3(sub3(this.camera.target, eye));
        let right = normalize3(cross3(forward, [0, 0, 1]));
        if (Math.hypot(right[0], right[1], right[2]) <= 1e-12) {
            right = [1, 0, 0];
        }
        const up = normalize3(cross3(right, forward));
        const panScale = this.camera.distance * 0.0015;
        const shift = add3(scale3(right, -dx * panScale), scale3(up, dy * panScale));
        this.camera.target = add3(this.camera.target, shift);
    }

    _viewMatrix() {
        const eye = this._eyePosition();
        const f = normalize3(sub3(this.camera.target, eye));
        let s = normalize3(cross3(f, [0, 0, 1]));
        if (Math.hypot(s[0], s[1], s[2]) <= 1e-12) {
            s = [1, 0, 0];
        }
        const u = normalize3(cross3(s, f));
        return new Float32Array([
            s[0], u[0], -f[0], 0,
            s[1], u[1], -f[1], 0,
            s[2], u[2], -f[2], 0,
            -dot3(s, eye), -dot3(u, eye), dot3(f, eye), 1,
        ]);
    }

    /**
     * Updates build plate dimensions and origin convention (`"corner"` or `"center"`).
     * @param {number} w
     * @param {number} d
     * @param {number} h
     * @param {"corner" | "center"} origin
     */
    setBed(w, d, h, origin = "corner") {
        const nextW = Math.max(10, Number(w) || 150);
        const nextD = Math.max(10, Number(d) || 150);
        const nextH = Math.max(10, Number(h) || 150);
        const nextOrigin = String(origin || "corner").toLowerCase() === "center" ? "center" : "corner";

        const changed =
            nextW !== this.bedWidth ||
            nextD !== this.bedDepth ||
            nextH !== this.bedHeight ||
            nextOrigin !== this.originMode;

        this.bedWidth = nextW;
        this.bedDepth = nextD;
        this.bedHeight = nextH;
        this.originMode = nextOrigin;

        if (changed) {
            this._rebuildBedGeometry();
            this.resetCamera();
        }
        this.requestRender();
    }

    /**
     * Resets orbit/pan/zoom camera to frame the current build plate.
     */
    resetCamera() {
        if (this.originMode === "center") {
            this.camera.target = [0, 0, Math.min(this.bedHeight * 0.12, 20)];
        } else {
            this.camera.target = [
                this.bedWidth * 0.5,
                this.bedDepth * 0.5,
                Math.min(this.bedHeight * 0.12, 20),
            ];
        }
        this.camera.yaw = -Math.PI / 4;
        this.camera.pitch = 0.61;
        this.camera.distance = Math.max(this.bedWidth, this.bedDepth) * 1.8;
        this.requestRender();
    }

    /**
     * Uploads STL triangle vertices (`px, py, pz, nx, ny, nz` = 6 floats per vertex).
     * @param {Float32Array | null} f32
     */
    setMeshFloats(f32) {
        const gl = this.gl;
        gl.bindBuffer(gl.ARRAY_BUFFER, this.meshBuffer);
        if (f32 && f32.length >= 18) {
            gl.bufferData(gl.ARRAY_BUFFER, f32, gl.STATIC_DRAW);
            this.meshVertexCount = Math.floor(f32.length / 6);
        } else {
            gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(0), gl.STATIC_DRAW);
            this.meshVertexCount = 0;
        }
        this.requestRender();
    }

    /**
     * Uploads sliced toolpath line segments (`x, y, z, r, g, b` = 6 floats per vertex).
     * @param {Float32Array | null} f32
     */
    setToolpathFloats(f32) {
        const gl = this.gl;
        gl.bindBuffer(gl.ARRAY_BUFFER, this.toolpathBuffer);
        if (f32 && f32.length >= 12) {
            gl.bufferData(gl.ARRAY_BUFFER, f32, gl.DYNAMIC_DRAW);
            this.toolpathVertexCount = Math.floor(f32.length / 6);
        } else {
            gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(0), gl.DYNAMIC_DRAW);
            this.toolpathVertexCount = 0;
        }
        this.requestRender();
    }

    /**
     * Controls whether the STL mesh is drawn.
     * @param {boolean} show
     */
    setShowMesh(show) {
        this.showMesh = Boolean(show);
        this.requestRender();
    }

    _rebuildBedGeometry() {
        const w = this.bedWidth;
        const d = this.bedDepth;
        const h = this.bedHeight;
        const center = this.originMode === "center";

        const minX = center ? -w * 0.5 : 0;
        const maxX = center ? w * 0.5 : w;
        const minY = center ? -d * 0.5 : 0;
        const maxY = center ? d * 0.5 : d;

        const lines = [];
        const minor = [0.165, 0.205, 0.275];
        const major = [0.245, 0.300, 0.390];
        const border = [0.39, 0.49, 0.64];
        const volume = [0.21, 0.26, 0.34];

        const zGrid = 0.0;
        const step = 10;

        if (center) {
            for (let x = 0; x <= maxX + 1e-6; x += step) {
                const c = Math.round(x) % 50 === 0 ? major : minor;
                pushLine(lines, x, minY, zGrid, x, maxY, zGrid, c[0], c[1], c[2]);
                if (x > 0) {
                    pushLine(lines, -x, minY, zGrid, -x, maxY, zGrid, c[0], c[1], c[2]);
                }
            }
            for (let y = 0; y <= maxY + 1e-6; y += step) {
                const c = Math.round(y) % 50 === 0 ? major : minor;
                pushLine(lines, minX, y, zGrid, maxX, y, zGrid, c[0], c[1], c[2]);
                if (y > 0) {
                    pushLine(lines, minX, -y, zGrid, maxX, -y, zGrid, c[0], c[1], c[2]);
                }
            }
        } else {
            for (let x = 0; x <= w + 1e-6; x += step) {
                const c = Math.round(x) % 50 === 0 ? major : minor;
                pushLine(lines, x, minY, zGrid, x, maxY, zGrid, c[0], c[1], c[2]);
            }
            for (let y = 0; y <= d + 1e-6; y += step) {
                const c = Math.round(y) % 50 === 0 ? major : minor;
                pushLine(lines, minX, y, zGrid, maxX, y, zGrid, c[0], c[1], c[2]);
            }
        }

        // Bed perimeter
        const zPerim = 0.02;
        pushLine(lines, minX, minY, zPerim, maxX, minY, zPerim, border[0], border[1], border[2]);
        pushLine(lines, maxX, minY, zPerim, maxX, maxY, zPerim, border[0], border[1], border[2]);
        pushLine(lines, maxX, maxY, zPerim, minX, maxY, zPerim, border[0], border[1], border[2]);
        pushLine(lines, minX, maxY, zPerim, minX, minY, zPerim, border[0], border[1], border[2]);

        // Build volume corner posts and top frame
        pushLine(lines, minX, minY, 0, minX, minY, h, volume[0], volume[1], volume[2]);
        pushLine(lines, maxX, minY, 0, maxX, minY, h, volume[0], volume[1], volume[2]);
        pushLine(lines, maxX, maxY, 0, maxX, maxY, h, volume[0], volume[1], volume[2]);
        pushLine(lines, minX, maxY, 0, minX, maxY, h, volume[0], volume[1], volume[2]);

        pushLine(lines, minX, minY, h, maxX, minY, h, volume[0], volume[1], volume[2]);
        pushLine(lines, maxX, minY, h, maxX, maxY, h, volume[0], volume[1], volume[2]);
        pushLine(lines, maxX, maxY, h, minX, maxY, h, volume[0], volume[1], volume[2]);
        pushLine(lines, minX, maxY, h, minX, minY, h, volume[0], volume[1], volume[2]);

        // Origin triad: X (red), Y (green), Z (blue)
        const axisLen = Math.min(24, Math.max(12, Math.min(w, d) * 0.16));
        const zTriad = 0.08;
        pushLine(lines, 0, 0, zTriad, axisLen, 0, zTriad, 0.96, 0.28, 0.28);
        pushLine(lines, 0, 0, zTriad, 0, axisLen, zTriad, 0.28, 0.90, 0.42);
        pushLine(lines, 0, 0, zTriad, 0, 0, zTriad + axisLen, 0.34, 0.62, 1.00);

        const gl = this.gl;
        const lineFloats = new Float32Array(lines);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.bedBuffer);
        gl.bufferData(gl.ARRAY_BUFFER, lineFloats, gl.STATIC_DRAW);
        this.bedVertexCount = Math.floor(lineFloats.length / 6);

        // Subtle bed plate quad slightly below z=0 so grid lines remain crisp
        const pz = -0.15;
        const plateFloats = new Float32Array([
            minX, minY, pz, 0, 0, 1,
            maxX, minY, pz, 0, 0, 1,
            maxX, maxY, pz, 0, 0, 1,
            minX, minY, pz, 0, 0, 1,
            maxX, maxY, pz, 0, 0, 1,
            minX, maxY, pz, 0, 0, 1,
        ]);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.bedPlateBuffer);
        gl.bufferData(gl.ARRAY_BUFFER, plateFloats, gl.STATIC_DRAW);
        this.bedPlateVertexCount = 6;
    }

    requestRender() {
        if (this._rafId) return;
        this._rafId = requestAnimationFrame(() => {
            this._rafId = 0;
            this.render();
        });
    }

    render() {
        const gl = this.gl;
        this._syncCanvasSize();

        gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

        const aspect = this.canvas.width / Math.max(1, this.canvas.height);
        const proj = perspectiveMat4(
            this.camera.fovDeg,
            aspect,
            this.camera.near,
            this.camera.far
        );
        const view = this._viewMatrix();
        const mvp = mulMat4(proj, view);

        // 1. Subtle build plate backing
        if (this.bedPlateVertexCount > 0) {
            gl.useProgram(this.meshProg);
            gl.uniformMatrix4fv(this.meshLoc.uMvp, false, mvp);
            gl.uniform3f(this.meshLoc.uColor, 0.10, 0.125, 0.175);
            gl.uniform1f(this.meshLoc.uAlpha, 1.0);
            gl.bindBuffer(gl.ARRAY_BUFFER, this.bedPlateBuffer);
            gl.enableVertexAttribArray(this.meshLoc.aPos);
            gl.vertexAttribPointer(this.meshLoc.aPos, 3, gl.FLOAT, false, 24, 0);
            gl.enableVertexAttribArray(this.meshLoc.aNormal);
            gl.vertexAttribPointer(this.meshLoc.aNormal, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.TRIANGLES, 0, this.bedPlateVertexCount);
        }

        // 2. Bed grid, build volume cage, and origin triad
        if (this.bedVertexCount > 0) {
            gl.useProgram(this.lineProg);
            gl.uniformMatrix4fv(this.lineLoc.uMvp, false, mvp);
            gl.uniform1f(this.lineLoc.uAlpha, 1.0);
            gl.bindBuffer(gl.ARRAY_BUFFER, this.bedBuffer);
            gl.enableVertexAttribArray(this.lineLoc.aPos);
            gl.vertexAttribPointer(this.lineLoc.aPos, 3, gl.FLOAT, false, 24, 0);
            gl.enableVertexAttribArray(this.lineLoc.aColor);
            gl.vertexAttribPointer(this.lineLoc.aColor, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.LINES, 0, this.bedVertexCount);
        }

        // 3. Sliced toolpaths
        if (this.toolpathVertexCount > 0) {
            gl.useProgram(this.lineProg);
            gl.uniformMatrix4fv(this.lineLoc.uMvp, false, mvp);
            gl.uniform1f(this.lineLoc.uAlpha, 1.0);
            gl.bindBuffer(gl.ARRAY_BUFFER, this.toolpathBuffer);
            gl.enableVertexAttribArray(this.lineLoc.aPos);
            gl.vertexAttribPointer(this.lineLoc.aPos, 3, gl.FLOAT, false, 24, 0);
            gl.enableVertexAttribArray(this.lineLoc.aColor);
            gl.vertexAttribPointer(this.lineLoc.aColor, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.LINES, 0, this.toolpathVertexCount);
        }

        // 4. Shaded STL mesh (ghosted when toolpaths are overlaid so infill stays visible)
        if (this.showMesh && this.meshVertexCount > 0) {
            const hasToolpaths = this.toolpathVertexCount > 0;
            gl.useProgram(this.meshProg);
            gl.uniformMatrix4fv(this.meshLoc.uMvp, false, mvp);
            gl.uniform3f(this.meshLoc.uColor, 0.30, 0.65, 0.90);

            if (hasToolpaths) {
                gl.enable(gl.BLEND);
                gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
                gl.depthMask(false);
                gl.uniform1f(this.meshLoc.uAlpha, 0.28);
            } else {
                gl.disable(gl.BLEND);
                gl.depthMask(true);
                gl.uniform1f(this.meshLoc.uAlpha, 1.0);
            }

            gl.bindBuffer(gl.ARRAY_BUFFER, this.meshBuffer);
            gl.enableVertexAttribArray(this.meshLoc.aPos);
            gl.vertexAttribPointer(this.meshLoc.aPos, 3, gl.FLOAT, false, 24, 0);
            gl.enableVertexAttribArray(this.meshLoc.aNormal);
            gl.vertexAttribPointer(this.meshLoc.aNormal, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.TRIANGLES, 0, this.meshVertexCount);

            if (hasToolpaths) {
                gl.depthMask(true);
                gl.disable(gl.BLEND);
            }
        }
    }
}
