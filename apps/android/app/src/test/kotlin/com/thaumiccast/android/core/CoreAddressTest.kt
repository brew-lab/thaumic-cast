package com.thaumiccast.android.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket

class CoreAddressTest {
    @Test
    fun `the connection to core sends each message at once`() {
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { core ->
            var noDelay: Boolean? = null
            val client = loopbackClient.newBuilder().addNetworkInterceptor { chain ->
                noDelay = chain.connection()!!.socket().tcpNoDelay
                throw IOException("seen enough")
            }.build()
            val call = client.newCall(CoreAddress(core.localPort, "token").wsRequest())
            assertThrows(IOException::class.java) { call.execute() }
            assertEquals(true, noDelay)
        }
    }
}
