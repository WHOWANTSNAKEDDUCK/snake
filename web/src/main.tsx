// Точка входа React: выбирает страницу приложения по адресу браузера.

import { createRoot } from "react-dom/client";
import { lazy, Suspense } from "react";
import { Landing } from "./Landing";
import { Training } from "./Training";
import { Display, Join, Participant } from "./live/Pages";
import "./style.css";

const Admin = lazy(() => import("./admin/Admin"));
const path = location.pathname.replace(/\/$/, "") || "/";
const admin = path === "/admin" || path.startsWith("/admin/");
const display = path.match(/^\/display\/(\d+)$/);
const participant = path.match(/^\/join\/(\d+)$/);
const joinCode = path.match(/^\/join\/([a-f0-9]{10})$/i);
createRoot(document.getElementById("root")!).render(admin
  ? <Suspense fallback={<p role="status">Загружаем панель…</p>}><Admin /></Suspense>
  : path === "/" ? <Landing />
    : path === "/training" ? <Training />
    : display ? <Display id={display[1]} />
      : participant && !joinCode ? <Participant id={participant[1]} />
        : path === "/join" || joinCode ? <Join initialCode={joinCode?.[1].toUpperCase()} /> : <Landing />);
