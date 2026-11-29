class Cynn < Formula
  desc "Codebase archaeology CLI & agent forensic primitive. Don't just blame it, trace its cynn."
  homepage "https://nayansrivastav.github.io/cynn/"
  version "0.2.7"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/NayanSrivastav/cynn/releases/download/v0.2.7/cynn-v0.2.7-aarch64-apple-darwin.tar.gz"
      sha256 "05c7453133d841ba54037c191d7f0958e539af3b6c8a5d3991f015e0f05cf8c2"

      def install
        bin.install "git-cynn" if File.exist?("git-cynn")
        bin.install "cynn" if File.exist?("cynn")
        bin.install_symlink bin/"cynn" => "git-cynn" unless File.exist?(bin/"git-cynn")
      end
    else
      url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.7.tar.gz"
      sha256 "be81321234a9291ad364e9066b53d3641dfde2547c9e8805efdcbcace4af56bf"
      depends_on "rust" => :build

      def install
        system "cargo", "install", *std_cargo_args
      end
    end
  end

  on_linux do
    url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.7.tar.gz"
    sha256 "be81321234a9291ad364e9066b53d3641dfde2547c9e8805efdcbcace4af56bf"
    depends_on "rust" => :build

    def install
      system "cargo", "install", *std_cargo_args
    end
  end

  test do
    system "#{bin}/cynn", "--version"
    system "#{bin}/git-cynn", "--version"
  end
end
