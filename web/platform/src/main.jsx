// first: in the werkplek the projects are fetched through it
import "./werkplek.js";
import React from "react";
import { createRoot } from "react-dom/client";
// The look of every OpenAEC tool: fonts, tokens and themes of the Blueprint (design 0.4), and the
// layout and ribbon of its standard application. Kept in src/blueprint, as the Blueprint has them.
import "./blueprint/openaec/openaec-fonts.css";
import "./blueprint/openaec/openaec-tokens.css";
import "./blueprint/themes.css";
import "./blueprint/App.css";
import "./blueprint/TitleBar.css";
import "./blueprint/StatusBar.css";
import "./blueprint/ribbon/Ribbon.css";
import App from "./App.jsx";
import "./styles.css";
import "./ProjectTree.css";

createRoot(document.getElementById("root")).render(<App />);
