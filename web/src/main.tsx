import { createRoot } from "react-dom/client";
import { lazy, Suspense } from "react";
import { Training } from "./Training";
import "./style.css";

const Admin = lazy(() => import("./admin/Admin"));
const admin = location.pathname === "/admin" || location.pathname.startsWith("/admin/");
createRoot(document.getElementById("root")!).render(admin
  ? <Suspense fallback={<p role="status">Загружаем панель…</p>}><Admin /></Suspense>
  : <Training />);
