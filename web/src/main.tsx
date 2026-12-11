import { render } from "@solidjs/web";
import { LucideProvider } from "@lucide/solid";
import { App } from "./App";
import "./styles/tokens.css";
import "./styles/shell.css";
import "./styles/sidebar.css";
import "./styles/forms.css";
import "./styles/ui.css";
import "./styles/motion.css";
import "./styles/scripts.css";
import "./styles/formsModule.css";

const root = document.getElementById("app");
if (!root) throw new Error("index.html has no #app element");
render(
  () => (
    <LucideProvider size={16} strokeWidth={1.5}>
      <App />
    </LucideProvider>
  ),
  root,
);
