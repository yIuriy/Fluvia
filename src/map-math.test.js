import test from "node:test";
import assert from "node:assert/strict";
import {
  TEMP_COLORS, IR_COLORS, SOIL_COLORS, RADAR_COLORS, colorAt, gradient, imageAge, infraredAt,
  interpolate, project, olderImage, tileList, unproject, valueAt, whereabouts,
} from "./map-math.js";

test("tiles cobrem a janela inteira", () => {
  const list = tileList(-30.03, -51.23, 6, [2.2, 2.2]);
  const pct = (s, k) => Number(s.match(new RegExp(`${k}:(?:calc\\()?(-?[\\d.]+)%`))[1]);
  for (const [pos, size] of [["left", "width"], ["top", "height"]]) {
    assert.ok(Math.min(...list.map((t) => pct(t.style, pos))) <= 0);
    assert.ok(Math.max(...list.map((t) => pct(t.style, pos) + pct(t.style, size))) >= 100);
  }
  assert.ok(list.some((t) => t.x === 22 && t.y === 37));
});

test("cores seguem o valor e não passam das pontas", () => {
  assert.deepEqual(colorAt(TEMP_COLORS, 0), [0x3b, 0x5b, 0xdb]);
  assert.deepEqual(colorAt(TEMP_COLORS, 99), [0x3d, 0x04, 0x18]);
  assert.deepEqual(colorAt(IR_COLORS, -60.6), [255, 0, 0]);
  assert.match(gradient(TEMP_COLORS, 0, 40), /^linear-gradient\(90deg, rgb\(59,91,219\) 0\.0%.*100\.0%\)$/);
});

test("malha: passa pelos pontos, varia entre eles e respeita falta de dado", () => {
  const [nx, ny] = [5, 4];
  const plane = Array.from({ length: nx * ny }, (_, k) => (k % nx) * 2 + Math.floor(k / nx));
  assert.equal(interpolate(plane, nx, ny, 2, 2), 6);
  assert.ok(Math.abs(interpolate(plane, nx, ny, 1.6, 1.4) - 4.6) < 1e-9);
  assert.equal(interpolate(plane, nx, ny, 4, 3), 11);
  assert.equal(interpolate(plane, nx, ny, 4.1, 0), null);
  const hole = plane.with(2 * nx + 2, null);
  assert.equal(interpolate(hole, nx, ny, 2.2, 2.2), null);
  assert.ok(Number.isFinite(interpolate(hole, nx, ny, 0.4, 0.3)));
});

test("projeção: ida e volta", () => {
  const p = unproject(...project(-31.77, -52.34));
  assert.ok(Math.abs(p.lat + 31.77) < 1e-9 && Math.abs(p.lon + 52.34) < 1e-9);
  assert.ok(Math.abs(unproject(129, 64).lon - (-180 + 360 / 128)) < 1e-9, "dá a volta no mundo");
});

test("onde fica o ponto", () => {
  const from = { name: "Pelotas", lat: -31.77, lon: -52.34 };
  assert.equal(whereabouts(from, { lat: -31.78, lon: -52.33 }), "Pelotas");
  assert.match(whereabouts(from, { lat: -30.77, lon: -52.34 }), /^111 km ao norte de Pelotas$/);
  assert.match(whereabouts(from, { lat: -31.77, lon: -53.4 }), /^100 km a oeste de Pelotas$/);
});

test("da cor de volta ao valor", () => {
  for (const [stops, step, tol] of [[SOIL_COLORS, 0.01, 0.005], [RADAR_COLORS, 1, 1.5]]) {
    const [min, max] = [stops[0][0], stops.at(-1)[0]];
    for (let v = min; v <= max; v += step) {
      assert.ok(Math.abs(valueAt(stops, colorAt(stops, v)) - v) <= tol, `${v}`);
    }
  }
});

test("infravermelho: o mesmo cinza é nuvem fria ou solo, conforme a volta", () => {
  // Uma linha de pixels com as temperaturas dadas.
  const strip = (temps) => ({
    width: temps.length, height: 1,
    data: temps.flatMap((t) => (t == null ? [0, 0, 0, 0] : [...colorAt(IR_COLORS, t), 255])),
  });
  const storm = strip([-50, -60, -65, -75, -75, -65, -60]);
  assert.ok(Math.abs(infraredAt(storm, 3, 0) + 75) < 1);
  const clear = strip([-40, -25, 5, 6, -25]);
  assert.ok(Math.abs(infraredAt(clear, 2, 0) - 5) < 1);
  assert.ok(Math.abs(infraredAt(clear, 0, 0) + 40) < 1);
  assert.equal(infraredAt(strip([null, 5]), 0, 0), null);
});

test("idade da imagem", () => {
  const now = new Date(2026, 11, 26, 16, 0).getTime();
  assert.equal(imageAge("2026-12-23", now), "23/12 · há 3 dias");
  assert.equal(imageAge("2026-12-25", now), "25/12 · ontem");
  assert.match(imageAge(new Date(now - 55 * 6e4).toISOString(), now), /^15:05 · há 55 min$/);
  assert.match(imageAge(new Date(now - 125 * 6e4).toISOString(), now), / · há 2 h 5 min$/);
});

test("imagem anterior muda a hora e o endereço", () => {
  const old = olderImage({ time: "2026-12-26T00:00:00Z", zoom: 6, url: "https://x/2026-12-26T00:00:00Z/{z}/{y}/{x}.png" });
  assert.deepEqual(old, { time: "2026-12-25T23:50:00Z", zoom: 6, url: "https://x/2026-12-25T23:50:00Z/{z}/{y}/{x}.png" });
  assert.equal(olderImage({ time: "2026-12-23", url: "" }), null);
});
