/*
 * Copyright (c) 2024-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.exceptions;

/**
 * The type Js error.
 * <p>
 * This is the base class for all JavaScript error types.
 * It corresponds to the JavaScript {@code Error} built-in object.
 *
 * @since 1.4.0
 */
public class JsError extends Exception {
    /**
     * The constant NAME - JavaScript error type name.
     */
    public static final String NAME = "Error";
    private String assignedMessage;
    private String assignedName;

    /**
     * Instantiates a new Js error.
     *
     * @since 1.4.0
     */
    public JsError() {
        super();
    }

    /**
     * Instantiates a new Js error.
     *
     * @param message the message
     * @since 1.4.0
     */
    public JsError(String message) {
        super(message);
    }

    /**
     * Instantiates a new Js error.
     *
     * @param message the message
     * @param cause   the cause
     * @since 1.4.0
     */
    public JsError(String message, Throwable cause) {
        super(message, cause);
    }

    /**
     * Instantiates a new Js error.
     *
     * @param cause the cause
     * @since 1.4.0
     */
    public JsError(Throwable cause) {
        super(cause);
    }

    /**
     * Gets the name of an error of this type whose name was not changed.
     *
     * @return the name
     * @since 3.0.0
     */
    protected String getDefaultName() {
        return NAME;
    }

    @Override
    public String getMessage() {
        return assignedMessage == null ? super.getMessage() : assignedMessage;
    }

    /**
     * Gets the name of this error.
     * <p>
     * Corresponds to JavaScript's {@code Error.prototype.name}.
     *
     * @return the name
     * @since 1.4.0
     */
    public String getName() {
        return assignedName == null ? getDefaultName() : assignedName;
    }

    /**
     * Sets the message, as an assignment to the property {@code message} does.
     *
     * @param message the message
     * @since 3.0.0
     */
    public void setMessage(String message) {
        assignedMessage = message;
    }

    /**
     * Sets the name, as an assignment to the property {@code name} does.
     *
     * @param name the name
     * @since 3.0.0
     */
    public void setName(String name) {
        assignedName = name;
    }

    /**
     * Gets the text of the error, which is {@code name: message}, or only one of them if the other one is empty.
     *
     * @return the text
     */
    @Override
    public String toString() {
        String name = getName();
        String message = getMessage();
        return message == null || message.isEmpty() ? String.valueOf(name)
                : name == null || name.isEmpty() ? message : name + ": " + message;
    }
}
