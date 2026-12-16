const mark = new URL("./arena-mark.svg", import.meta.url).href;

export function Brand({ href = "/" }: { href?: string }) {
  return <a className="brand" href={href}>
    <img className="brand-icon" src={mark} width={34} height={34} alt="" />
    <span>Алгоритм<span className="brand-accent">.Арена</span></span>
  </a>;
}
