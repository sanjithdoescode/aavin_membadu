import { AlertTriangle, ChevronDown, ChevronUp, Copy, Check, RotateCcw, Home } from "lucide-react";
import { Component, type ErrorInfo, type ReactNode } from "react";

interface ErrorBoundaryProps {
  children: ReactNode;
  onResetView?: () => void;
  scopeLabel?: string;
}

interface ErrorBoundaryState {
  hasError: boolean;
  error: Error | null;
  showDetails: boolean;
  copied: boolean;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    hasError: false,
    error: null,
    showDetails: false,
    copied: false,
  };

  static getDerivedStateFromError(error: Error): Partial<ErrorBoundaryState> {
    return { hasError: true, error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("ErrorBoundary caught an unexpected UI error:", error, info.componentStack);
  }

  private handleReload = () => {
    window.location.reload();
  };

  private handleResetView = () => {
    this.setState({
      hasError: false,
      error: null,
      showDetails: false,
      copied: false,
    });
    if (this.props.onResetView) {
      this.props.onResetView();
    } else if (window.location.pathname !== "/app") {
      window.location.assign("/app");
    }
  };

  private handleCopyError = async () => {
    const message = this.state.error?.message || "Unknown render error";
    try {
      await navigator.clipboard.writeText(message);
      this.setState({ copied: true });
      window.setTimeout(() => {
        this.setState({ copied: false });
      }, 2000);
    } catch {
      // Clipboard API may be unavailable in restricted contexts
    }
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const errorMessage = this.state.error?.message || "An unexpected interface error occurred.";
    const scopeText = this.props.scopeLabel ? ` (${this.props.scopeLabel})` : "";

    return (
      <div
        role="alert"
        aria-live="assertive"
        className="flex min-h-[320px] w-full items-center justify-center p-4 sm:p-8"
      >
        <div className="w-full max-w-lg rounded-2xl border border-slate-200 bg-white p-6 text-slate-900 shadow-lg dark:border-slate-800 dark:bg-slate-900 dark:text-slate-100">
          <div className="flex items-start gap-3">
            <div className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-amber-500/15 text-amber-600 dark:bg-amber-400/15 dark:text-amber-400">
              <AlertTriangle className="size-5" aria-hidden="true" />
            </div>
            <div className="min-w-0 flex-1">
              <h2 className="text-base font-semibold tracking-tight">
                Something went wrong while displaying Aavin Membadu{scopeText}
              </h2>
              <p className="mt-1.5 text-sm leading-relaxed text-slate-600 dark:text-slate-400">
                Your member records and database state are safe. You can reset the view to Records or reload the
                workspace to continue.
              </p>
            </div>
          </div>

          <div className="mt-5 flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              onClick={this.handleReload}
              className="inline-flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-lg bg-[#278ecd] px-3.5 text-xs font-medium text-white shadow-sm transition-colors hover:bg-[#1f7ab5] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#278ecd]"
            >
              <RotateCcw className="size-3.5" aria-hidden="true" />
              Reload Workspace
            </button>

            <button
              type="button"
              onClick={this.handleResetView}
              className="inline-flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-slate-50 px-3.5 text-xs font-medium text-slate-800 transition-colors hover:bg-slate-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#278ecd] dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:hover:bg-slate-700"
            >
              <Home className="size-3.5" aria-hidden="true" />
              Reset View to Records
            </button>
          </div>

          <div className="mt-4 border-t border-slate-200 pt-3 dark:border-slate-800">
            <button
              type="button"
              onClick={() => this.setState((s) => ({ showDetails: !s.showDetails }))}
              aria-expanded={this.state.showDetails}
              className="inline-flex cursor-pointer items-center gap-1 text-xs font-medium text-slate-500 transition-colors hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200"
            >
              {this.state.showDetails ? (
                <ChevronUp className="size-3.5" aria-hidden="true" />
              ) : (
                <ChevronDown className="size-3.5" aria-hidden="true" />
              )}
              Technical details
            </button>

            {this.state.showDetails && (
              <div className="mt-2.5 rounded-lg border border-slate-200 bg-slate-50 p-3 dark:border-slate-700 dark:bg-slate-950/60">
                <div className="flex items-start justify-between gap-2">
                  <code className="block max-h-28 overflow-auto break-words font-mono text-[11px] leading-relaxed text-slate-700 dark:text-slate-300">
                    {errorMessage}
                  </code>
                  <button
                    type="button"
                    onClick={() => void this.handleCopyError()}
                    aria-label="Copy technical error message"
                    className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-md border border-slate-200 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
                  >
                    {this.state.copied ? (
                      <>
                        <Check className="size-3 text-emerald-500" aria-hidden="true" />
                        Copied
                      </>
                    ) : (
                      <>
                        <Copy className="size-3" aria-hidden="true" />
                        Copy
                      </>
                    )}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    );
  }
}
