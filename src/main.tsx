import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";

document.addEventListener("contextmenu", (e) => {
  const inField = e.target instanceof Element && e.target.closest("input, textarea") !== null;
  if (!inField && !window.getSelection()?.toString()) e.preventDefault();
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(<App />);
