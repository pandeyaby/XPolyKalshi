#!/bin/bash
set -e

echo "🧪 Testing Prediction Market Bot Locally"

# Check for .env
if [ ! -f ".env" ]; then
    echo "⚠️  No .env file found. Creating from example..."
    cp .env.example .env
    echo "❗ Edit .env with your API keys before running"
    exit 1
fi

# Build
echo "🔨 Building..."
cargo build --release

# Run tests
echo "🧪 Running tests..."
cargo test

# Paper mode (simulation)
echo "📝 Starting paper trading mode..."
echo "Press Ctrl+C to stop"
cargo run --release

echo "✅ Test complete!"
