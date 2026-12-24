import { render } from "@solidjs/web"

import App from "./App"
import "./index.css"
document.documentElement.classList.add("dark")
const root = document.getElementById("root")
if (!root) throw new Error("index.html has no #root")
render(() => <App />, root)
