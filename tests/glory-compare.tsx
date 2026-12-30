import { createRoot } from "react-dom/client";
import "../src/index.css";
import { GloryLevelBadge } from "../src/components/danmaku/Badges";

const WEALTH_BASE = "/@fs/D:/Code/DeskRadio/DeskRadio/src-tauri/resources/wealth-level";

function ComparePage() {
  const levels = Array.from({ length: 80 }, (_, index) => index + 1);
  return (
    <>
      <header className="compare-header">
        <h1>荣耀等级图标对比：原图 / 精细复刻（经典）/ 轻量矢量</h1>
        <p>
          1–80 级逐行并排展示：左列为原图（108×48 webp），中列为经典模式精细复刻
          SVG，右列为轻量模式 SVG（48px 高）。80 级经典模式使用原图动图，轻量模式使用矢量。
        </p>
        <div className="compare-columns" aria-hidden="true">
          <span className="compare-level-head">等级</span>
          <span>原图（webp）</span>
          <span>精细复刻 SVG（经典）</span>
          <span>轻量模式 SVG</span>
        </div>
      </header>
      <div className="compare-grid">
        {levels.map((level) => {
          const isMax = level === 80;
          return (
            <section
              className={`compare-row${isMax ? " compare-row-max" : ""}`}
              key={level}
              data-level={level}
            >
              <span className="compare-level">Lv.{level}</span>
              <div className="compare-cell">
                <img
                  src={`${WEALTH_BASE}/${level}.webp`}
                  alt={`原图 ${level} 级`}
                  width={108}
                  height={48}
                  loading="lazy"
                />
              </div>
              <div className="compare-cell">
                {isMax ? (
                  <img
                    src={`${WEALTH_BASE}/${level}.webp`}
                    alt={`经典模式 ${level} 级原图（动图）`}
                    width={108}
                    height={48}
                    loading="lazy"
                  />
                ) : (
                  <GloryLevelBadge
                    variant="classic"
                    level={level}
                    metaHeight={48}
                    label={`经典模式荣耀等级 ${level}`}
                  />
                )}
              </div>
              <div className="compare-cell compare-cell-light">
                <GloryLevelBadge
                  variant="light"
                  level={level}
                  metaHeight={48}
                  label={`轻量模式荣耀等级 ${level}`}
                />
              </div>
              {isMax ? (
                <span className="compare-note">经典模式使用原图动图，轻量模式使用矢量</span>
              ) : null}
            </section>
          );
        })}
      </div>
    </>
  );
}

createRoot(document.getElementById("root")!).render(<ComparePage />);
