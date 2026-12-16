import { useEffect, useRef } from "react";

type Point = { x: number; y: number };
type Particle = Point & { home: Point; vx: number; vy: number; size: number; alpha: number; tone: string; phase: number };

// Cubic curves describe the spine from the tapered tail to the head.
const spine = [
  [[-.04, .89], [.09, .72], [.39, 1.01], [.63, .85]],
  [[.63, .85], [.91, .68], [.98, .83], [.96, .61]],
  [[.96, .61], [.94, .43], [.71, .72], [.66, .53]],
  [[.66, .53], [.58, .26], [.74, .17], [.87, .28]],
];

function trace(width: number, height: number) {
  const narrow = width < 720;
  const points: Point[] = [];
  for (const curve of spine) {
    for (let index = 0; index <= 150; index++) {
      const t = index / 150;
      const weights = [(1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3];
      const x = curve.reduce((sum, point, i) => sum + point[0] * weights[i], 0);
      const y = curve.reduce((sum, point, i) => sum + point[1] * weights[i], 0);
      points.push({ x: (narrow ? .12 + x * .76 : x) * width, y: (narrow ? .65 + y * .32 : y) * height });
    }
  }
  return points;
}

function populate(width: number, height: number): Particle[] {
  const narrow = width < 720;
  let seed = 7193;
  const random = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  const path = trace(width, height);
  const radius = Math.max(19, Math.min(67, height * .103, width * .052));
  const particles: Particle[] = [];
  const palette = ["#174b35", "#206647", "#37825a", "#73a873", "#8ba875"];
  function add(x: number, y: number, shade: number, detail = false) {
    const behindText = narrow ? .24 + .44 * Math.min(1, Math.max(0, (y / height - .69) / .16)) : .17 + .83 * Math.min(1, Math.max(0, (x / width - .42) / .23));
    particles.push({
      home: { x, y }, x, y, vx: 0, vy: 0, phase: random() * Math.PI * 2,
      alpha: Math.min(.95, shade * (.49 + random() * .52)) * behindText,
      size: (detail ? 1.3 : .65) + random() ** 2 * (narrow ? 1.85 : 2.45),
      tone: palette[Math.floor(random() * palette.length)],
    });
  }

  let progress = 0;
  let distance = 0;
  const lengths = path.map((point, index) => {
    if (index) distance += Math.hypot(point.x - path[index - 1].x, point.y - path[index - 1].y);
    return distance;
  });
  const spacing = narrow ? 5.3 : 6.4;
  for (let offset = spacing; offset < distance - radius * .55; offset += spacing) {
    while (lengths[progress] < offset) progress++;
    const p = path[progress];
    const prev = path[progress - 1];
    const segment = Math.hypot(p.x - prev.x, p.y - prev.y) || 1;
    const nx = -(p.y - prev.y) / segment;
    const ny = (p.x - prev.x) / segment;
    const fraction = offset / distance;
    const thick = radius * (.09 + .91 * Math.min(1, fraction * 2.3)) * (.93 + .07 * Math.cos(fraction * 12));
    for (let lane = -thick; lane <= thick; lane += spacing) {
      const lateral = lane / thick;
      if (random() < .08) continue;
      const wobble = (random() - .5) * spacing * .95;
      const shift = (random() - .5) * spacing;
      add(p.x + nx * (lane + wobble) + ny * shift, p.y + ny * (lane + wobble) - nx * shift,
        .33 + .57 * Math.exp(-((lateral - .34) ** 2) * 3.2));
    }
  }

  const head = path[path.length - 1];
  const neck = path[path.length - 19];
  const length = Math.hypot(head.x - neck.x, head.y - neck.y);
  const tx = (head.x - neck.x) / length;
  const ty = (head.y - neck.y) / length;
  const transform = (u: number, v: number) => ({ x: head.x + tx * u - ty * v, y: head.y + ty * u + tx * v });
  for (let u = -radius * 1.06; u < radius * 1.22; u += spacing) {
    for (let v = -radius; v < radius; v += spacing) {
      const ju = u + (random() - .5) * spacing;
      const jv = v + (random() - .5) * spacing;
      if ((ju / (radius * 1.25)) ** 2 + (jv / (radius * .82)) ** 2 > 1) continue;
      if (Math.hypot(ju - radius * .41, Math.abs(jv) - radius * .45) < radius * .17) continue;
      const point = transform(ju, jv);
      add(point.x, point.y, .64 + .3 * Math.max(0, 1 - Math.abs(jv) / radius));
    }
  }
  for (const sign of [-1, 1]) {
    const eye = transform(radius * .43, sign * radius * .45);
    add(eye.x, eye.y, 1, true);
    const glint = transform(radius * .39, sign * radius * .48);
    add(glint.x, glint.y, .89, true);
  }
  return particles;
}

export function ParticleBackground() {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const hero = canvas?.parentElement;
    const context = canvas?.getContext("2d");
    if (!canvas || !hero || !context) return;

    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    let width = 0;
    let height = 0;
    let particles: Particle[] = [];
    let pointer: Point | null = null;
    let frame = 0;
    let last = 0;
    let visible = true;
    const interaction = 126;

    function draw(time: number, moving: boolean) {
      context!.clearRect(0, 0, width, height);
      const step = last ? Math.min((time - last) / 16.67, 1.7) : 1;
      last = time;
      for (const particle of particles) {
        if (moving) {
          const phase = time * .001 + particle.phase;
          let ax = (particle.home.x + Math.sin(phase) * 1.7 - particle.x) * .036;
          let ay = (particle.home.y + Math.cos(phase * .86) * 1.6 - particle.y) * .036;
          if (pointer) {
            const dx = particle.x - pointer.x;
            const dy = particle.y - pointer.y;
            const distance = Math.hypot(dx, dy);
            if (distance < interaction && distance > .01) {
              const force = (1 - distance / interaction) ** 2 * 4.7;
              ax += dx / distance * force;
              ay += dy / distance * force;
            }
          }
          const damping = .83 ** step;
          particle.vx = (particle.vx + ax * step) * damping;
          particle.vy = (particle.vy + ay * step) * damping;
          particle.x += particle.vx * step;
          particle.y += particle.vy * step;
        }
        context!.fillStyle = particle.tone;
        context!.globalAlpha = particle.alpha;
        context!.beginPath();
        context!.arc(moving ? particle.x : particle.home.x, moving ? particle.y : particle.home.y, particle.size, 0, 2 * Math.PI);
        context!.fill();
      }
      context!.globalAlpha = 1;
    }

    function animate(time: number) {
      draw(time, true);
      frame = requestAnimationFrame(animate);
    }

    function schedule() {
      cancelAnimationFrame(frame);
      last = 0;
      draw(0, false);
      if (visible && !motion.matches) frame = requestAnimationFrame(animate);
    }

    const resize = () => {
      const bounds = canvas.getBoundingClientRect();
      width = bounds.width;
      height = bounds.height;
      const ratio = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      particles = populate(width, height);
      schedule();
    };
    const move = (event: PointerEvent) => {
      if (motion.matches || event.pointerType === "touch") return;
      const bounds = canvas.getBoundingClientRect();
      pointer = { x: event.clientX - bounds.left, y: event.clientY - bounds.top };
    };
    const leave = () => { pointer = null; };
    const observer = new ResizeObserver(resize);
    const intersection = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      schedule();
    });
    observer.observe(hero);
    intersection.observe(hero);
    hero.addEventListener("pointermove", move);
    hero.addEventListener("pointerleave", leave);
    motion.addEventListener("change", schedule);
    window.addEventListener("resize", resize);
    resize();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      intersection.disconnect();
      hero.removeEventListener("pointermove", move);
      hero.removeEventListener("pointerleave", leave);
      motion.removeEventListener("change", schedule);
      window.removeEventListener("resize", resize);
    };
  }, []);

  return <canvas ref={canvasRef} className="landing-particles" aria-hidden="true" />;
}
