import { render } from "@solidjs/web";
import { App } from "./App";
import "./styles/tokens.css";
import "./styles/shell.css";
import "./styles/sidebar.css";
import "./styles/forms.css";
import "./styles/ui.css";
import "./styles/scripts.css";
import "./styles/formsModule.css";

const root = document.getElementById("app");
if (!root) throw new Error("index.html has no #app element");
render(() => <App />, root);
