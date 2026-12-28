import { Link } from "@tanstack/react-router";

export function NotFound() {
  return (
    <main>
      <div className="hero">
        <h1>There is no page here.</h1>
        <div className="downloads">
          <Link to="/" className="download">
            <span>Back to Huss</span>
          </Link>
        </div>
      </div>
    </main>
  );
}
