import { MongoClient } from "mongodb";

export default async function globalTeardown() {
  const dbName = process.env.E2E_MONGODB_DB;
  if (!dbName || !dbName.startsWith("aavin_membadu_e2e")) {
    return;
  }

  const uri = process.env.MONGODB_URI || "mongodb://127.0.0.1:27017";
  const client = new MongoClient(uri, {
    connectTimeoutMS: 5000,
    serverSelectionTimeoutMS: 5000,
  });

  try {
    await client.connect();
    await client.db(dbName).dropDatabase();
  } finally {
    await client.close();
  }
}
