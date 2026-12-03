// The route for the porting-architecture visualization record. The
// record is a standalone HTML artifact, not markdown: Docusaurus's
// docs plugin only compiles .md/.mdx (its MDX loader rule is
// /\.mdx?$/), so the record cannot be a doc, and a static file is not
// a valid link target. This placeholder exists so the record's URL,
// the links that cite it, and its redirect entry validate at build
// time; the dropterm-porting-record plugin overwrites this page's
// emitted file with the record's verbatim bytes after the build, so
// what ships is the record itself, never this page.
import React from "react";
import Layout from "@theme/Layout";

export default function PortingArchitecture() {
  return (
    <Layout>
      <main className="container margin-vert--xl">
        <h1>DropTerm port architecture</h1>
        <p>
          This page serves a standalone artifact. Its bytes are copied
          over this file once the build is done.
        </p>
      </main>
    </Layout>
  );
}
