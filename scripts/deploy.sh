#!/bin/bash
set -e

echo "🚀 Deploying Prediction Market Bot to VPS"

# Check if running as root
if [ "$EUID" -ne 0 ]; then 
    echo "Please run as root (sudo)"
    exit 1
fi

# Update system
echo "📦 Updating system..."
apt-get update
apt-get upgrade -y

# Install Docker if not present
if ! command -v docker &> /dev/null; then
    echo "🐳 Installing Docker..."
    curl -fsSL https://get.docker.com | sh
    systemctl enable docker
    systemctl start docker
fi

# Install Docker Compose if not present
if ! command -v docker-compose &> /dev/null; then
    echo "🐳 Installing Docker Compose..."
    curl -L "https://github.com/docker/compose/releases/download/v2.23.0/docker-compose-$(uname -s)-$(uname -m)" \
        -o /usr/local/bin/docker-compose
    chmod +x /usr/local/bin/docker-compose
fi

# Create app directory
APP_DIR="/opt/prediction-bot"
mkdir -p $APP_DIR
cd $APP_DIR

# Clone or update repository
if [ -d ".git" ]; then
    echo "📥 Updating repository..."
    git pull
else
    echo "📥 Cloning repository..."
    # Replace with actual repo URL
    git clone https://github.com/yourusername/prediction-market-bot.git .
fi

# Check for .env file
if [ ! -f ".env" ]; then
    echo "⚠️  No .env file found!"
    echo "Creating .env from example..."
    cp .env.example .env
    echo ""
    echo "❗ IMPORTANT: Edit .env with your API keys:"
    echo "   nano $APP_DIR/.env"
    echo ""
    read -p "Press enter after editing .env..."
fi

# Build and start
echo "🔨 Building Docker image..."
docker-compose build

echo "🚀 Starting bot..."
docker-compose up -d

echo ""
echo "✅ Deployment complete!"
echo ""
echo "📊 View logs:"
echo "   docker logs -f prediction-bot"
echo ""
echo "⏹️  Stop bot:"
echo "   docker-compose down"
echo ""
echo "🔄 Restart bot:"
echo "   docker-compose restart"
echo ""
echo "💾 Database location:"
echo "   $APP_DIR/data/trades.db"
echo ""
