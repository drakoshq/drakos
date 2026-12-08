import { Mark } from "./components/Mark";

export function App() {
  return (
    <div className="app" style={{ alignItems: "center", justifyContent: "center" }}>
      <span className="mark" style={{ width: 52, height: 52 }}>
        <Mark />
      </span>
    </div>
  );
}
